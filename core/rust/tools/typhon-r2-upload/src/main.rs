use std::collections::{BTreeMap, HashMap};
use std::env;
use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};

type HmacSha256 = Hmac<Sha256>;

const PART_SIZE: usize = 50 * 1024 * 1024; // 50 MiB
const REGION: &str = "auto";
const SERVICE: &str = "s3";

#[derive(Debug, Clone)]
struct R2Config {
    endpoint: String,
    bucket: String,
    access_key_id: String,
    secret_access_key: String,
}

fn print_help() {
    println!(
        "typhon-r2-upload - Upload a file to Cloudflare R2 via S3 multipart (AWS SigV4)\n\n\
         USAGE:\n    \
             typhon-r2-upload <FILE> [KEY]\n    \
             typhon-r2-upload --help\n\n\
         ENVIRONMENT:\n    \
             R2_ENV                 Path to env file (default: ~/.config/typhon/r2-upload.env)\n    \
             R2_ENDPOINT            S3 endpoint URL (or derived from R2_ACCOUNT_ID)\n    \
             R2_ACCOUNT_ID          Cloudflare account ID\n    \
             R2_BUCKET              Target R2 bucket name\n    \
             R2_ACCESS_KEY_ID       R2 access key ID\n    \
             R2_SECRET_ACCESS_KEY   R2 secret access key"
    );
}

fn parse_env_str(content: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = trimmed.split_once('=') {
            let key = k.trim().to_string();
            let mut val = v.trim().to_string();
            if (val.starts_with('"') && val.ends_with('"') && val.len() >= 2)
                || (val.starts_with('\'') && val.ends_with('\'') && val.len() >= 2)
            {
                val = val[1..val.len() - 1].to_string();
            }
            map.insert(key, val);
        }
    }
    map
}

fn load_config() -> Result<R2Config, String> {
    let env_path = match env::var("R2_ENV") {
        Ok(p) if !p.is_empty() => PathBuf::from(p),
        _ => {
            let home = env::var("HOME").map_err(|_| "HOME environment variable not set")?;
            Path::new(&home).join(".config/typhon/r2-upload.env")
        }
    };

    let mut vars = if env_path.exists() {
        let content = std::fs::read_to_string(&env_path)
            .map_err(|e| format!("Failed to read env file {}: {e}", env_path.display()))?;
        parse_env_str(&content)
    } else {
        HashMap::new()
    };

    for key in [
        "R2_ENDPOINT",
        "R2_ACCOUNT_ID",
        "R2_BUCKET",
        "R2_ACCESS_KEY_ID",
        "R2_SECRET_ACCESS_KEY",
    ] {
        if let Ok(val) = env::var(key) {
            if !val.is_empty() {
                vars.insert(key.to_string(), val);
            }
        }
    }

    let endpoint = match vars.get("R2_ENDPOINT").filter(|s| !s.is_empty()) {
        Some(ep) => ep.trim_end_matches('/').to_string(),
        None => {
            let account_id = vars
                .get("R2_ACCOUNT_ID")
                .filter(|s| !s.is_empty())
                .ok_or("Missing R2_ENDPOINT or R2_ACCOUNT_ID")?;
            format!("https://{account_id}.r2.cloudflarestorage.com")
        }
    };

    let bucket = vars
        .get("R2_BUCKET")
        .filter(|s| !s.is_empty())
        .ok_or("Missing R2_BUCKET")?
        .clone();
    let access_key_id = vars
        .get("R2_ACCESS_KEY_ID")
        .filter(|s| !s.is_empty())
        .ok_or("Missing R2_ACCESS_KEY_ID")?
        .clone();
    let secret_access_key = vars
        .get("R2_SECRET_ACCESS_KEY")
        .filter(|s| !s.is_empty())
        .ok_or("Missing R2_SECRET_ACCESS_KEY")?
        .clone();

    Ok(R2Config {
        endpoint,
        bucket,
        access_key_id,
        secret_access_key,
    })
}

fn sha256_hex(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hex::encode(hasher.finalize())
}

fn hmac_sha256(key: &[u8], data: &[u8]) -> Vec<u8> {
    let mut mac = HmacSha256::new_from_slice(key).expect("HMAC can take key of any size");
    mac.update(data);
    mac.finalize().into_bytes().to_vec()
}

fn derive_signing_key(secret: &str, date_stamp: &str, region: &str, service: &str) -> Vec<u8> {
    let k_date = hmac_sha256(format!("AWS4{secret}").as_bytes(), date_stamp.as_bytes());
    let k_region = hmac_sha256(&k_date, region.as_bytes());
    let k_service = hmac_sha256(&k_region, service.as_bytes());
    hmac_sha256(&k_service, b"aws4_request")
}

fn uri_encode(input: &str, encode_slash: bool) -> String {
    let mut out = String::with_capacity(input.len());
    for b in input.bytes() {
        let is_unreserved = b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~');
        if is_unreserved || (!encode_slash && b == b'/') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

fn canonical_query_string(params: &[(&str, &str)]) -> String {
    let mut encoded: Vec<(String, String)> = params
        .iter()
        .map(|(k, v)| (uri_encode(k, true), uri_encode(v, true)))
        .collect();
    encoded.sort();
    encoded
        .into_iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join("&")
}

/// Returns (amz_date "YYYYMMDDTHHMMSSZ", date_stamp "YYYYMMDD") in UTC.
fn utc_timestamps() -> (String, String) {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = rem / 3_600;
    let min = (rem % 3_600) / 60;
    let sec = rem % 60;

    // Howard Hinnant's civil_from_days algorithm
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };

    let date_stamp = format!("{year:04}{m:02}{d:02}");
    let amz_date = format!("{date_stamp}T{hour:02}{min:02}{sec:02}Z");
    (amz_date, date_stamp)
}

fn sign_request(
    method: &str,
    host: &str,
    canonical_uri: &str,
    query_params: &[(&str, &str)],
    payload_hash: &str,
    extra_headers: &[(&str, &str)],
    cfg: &R2Config,
    amz_date: &str,
    date_stamp: &str,
) -> BTreeMap<String, String> {
    let mut headers = BTreeMap::new();
    headers.insert("host".to_string(), host.to_string());
    headers.insert("x-amz-content-sha256".to_string(), payload_hash.to_string());
    headers.insert("x-amz-date".to_string(), amz_date.to_string());
    for (k, v) in extra_headers {
        headers.insert(k.to_ascii_lowercase(), v.trim().to_string());
    }

    let canonical_headers: String = headers
        .iter()
        .map(|(k, v)| format!("{k}:{v}\n"))
        .collect();
    let signed_headers: String = headers.keys().cloned().collect::<Vec<_>>().join(";");
    let canonical_query = canonical_query_string(query_params);

    let canonical_request = format!(
        "{method}\n{canonical_uri}\n{canonical_query}\n{canonical_headers}\n{signed_headers}\n{payload_hash}"
    );

    let credential_scope = format!("{date_stamp}/{REGION}/{SERVICE}/aws4_request");
    let string_to_sign = format!(
        "AWS4-HMAC-SHA256\n{amz_date}\n{credential_scope}\n{}",
        sha256_hex(canonical_request.as_bytes())
    );

    let signing_key = derive_signing_key(&cfg.secret_access_key, date_stamp, REGION, SERVICE);
    let signature = hex::encode(hmac_sha256(&signing_key, string_to_sign.as_bytes()));

    let authorization = format!(
        "AWS4-HMAC-SHA256 Credential={}/{credential_scope}, SignedHeaders={signed_headers}, Signature={signature}",
        cfg.access_key_id
    );
    headers.insert("authorization".to_string(), authorization);
    headers
}

fn extract_host(endpoint: &str) -> Result<&str, String> {
    let stripped = endpoint
        .strip_prefix("https://")
        .or_else(|| endpoint.strip_prefix("http://"))
        .ok_or_else(|| format!("Invalid endpoint URL: {endpoint}"))?;
    Ok(stripped.split('/').next().unwrap_or(stripped))
}

fn extract_upload_id(xml: &str) -> Result<String, String> {
    let start_tag = "<UploadId>";
    let end_tag = "</UploadId>";
    let start = xml
        .find(start_tag)
        .ok_or("Missing <UploadId> in CreateMultipartUpload response")?
        + start_tag.len();
    let end = xml[start..]
        .find(end_tag)
        .ok_or("Missing </UploadId> in CreateMultipartUpload response")?;
    Ok(xml[start..start + end].trim().to_string())
}

fn build_complete_multipart_xml(parts: &[(usize, String)]) -> String {
    let mut xml = String::from("<CompleteMultipartUpload>");
    for (part_num, etag) in parts {
        xml.push_str(&format!(
            "<Part><PartNumber>{part_num}</PartNumber><ETag>{etag}</ETag></Part>"
        ));
    }
    xml.push_str("</CompleteMultipartUpload>");
    xml
}

fn apply_headers(
    mut req: ureq::Request,
    headers: &BTreeMap<String, String>,
) -> ureq::Request {
    for (k, v) in headers {
        if k != "host" {
            req = req.set(k, v);
        }
    }
    req
}

fn create_multipart_upload(
    agent: &ureq::Agent,
    cfg: &R2Config,
    host: &str,
    canonical_uri: &str,
) -> Result<String, String> {
    let empty_hash = sha256_hex(b"");
    let (amz_date, date_stamp) = utc_timestamps();
    let headers = sign_request(
        "POST",
        host,
        canonical_uri,
        &[("uploads", "")],
        &empty_hash,
        &[("content-type", "application/octet-stream")],
        cfg,
        &amz_date,
        &date_stamp,
    );
    let url = format!("{}{}?uploads=", cfg.endpoint, canonical_uri);
    let resp = apply_headers(agent.post(&url), &headers)
        .call()
        .map_err(|e| format!("CreateMultipartUpload failed: {e}"))?;
    let body = resp
        .into_string()
        .map_err(|e| format!("Failed reading CreateMultipartUpload body: {e}"))?;
    extract_upload_id(&body)
}

fn upload_part_with_retry(
    agent: &ureq::Agent,
    cfg: &R2Config,
    host: &str,
    canonical_uri: &str,
    upload_id: &str,
    part_num: usize,
    chunk: &[u8],
) -> Result<String, String> {
    let payload_hash = sha256_hex(chunk);
    let part_str = part_num.to_string();
    let query_params = [("partNumber", part_str.as_str()), ("uploadId", upload_id)];
    let qs = canonical_query_string(&query_params);
    let url = format!("{}{}?{}", cfg.endpoint, canonical_uri, qs);

    let mut last_err = String::new();
    for attempt in 1..=3 {
        let (amz_date, date_stamp) = utc_timestamps();
        let headers = sign_request(
            "PUT",
            host,
            canonical_uri,
            &query_params,
            &payload_hash,
            &[],
            cfg,
            &amz_date,
            &date_stamp,
        );
        match apply_headers(agent.put(&url), &headers).send_bytes(chunk) {
            Ok(resp) => {
                let etag = resp
                    .header("ETag")
                    .or_else(|| resp.header("etag"))
                    .ok_or("Missing ETag header in UploadPart response")?
                    .to_string();
                return Ok(etag);
            }
            Err(e) => {
                last_err = format!("UploadPart {part_num} attempt {attempt} failed: {e}");
                std::thread::sleep(Duration::from_secs(attempt as u64 * 2));
            }
        }
    }
    Err(last_err)
}

fn complete_multipart_upload(
    agent: &ureq::Agent,
    cfg: &R2Config,
    host: &str,
    canonical_uri: &str,
    upload_id: &str,
    parts: &[(usize, String)],
) -> Result<(), String> {
    let xml = build_complete_multipart_xml(parts);
    let payload_hash = sha256_hex(xml.as_bytes());
    let query_params = [("uploadId", upload_id)];
    let qs = canonical_query_string(&query_params);
    let url = format!("{}{}?{}", cfg.endpoint, canonical_uri, qs);

    let (amz_date, date_stamp) = utc_timestamps();
    let headers = sign_request(
        "POST",
        host,
        canonical_uri,
        &query_params,
        &payload_hash,
        &[("content-type", "application/xml")],
        cfg,
        &amz_date,
        &date_stamp,
    );
    apply_headers(agent.post(&url), &headers)
        .send_string(&xml)
        .map_err(|e| format!("CompleteMultipartUpload failed: {e}"))?;
    Ok(())
}

fn abort_multipart_upload(
    agent: &ureq::Agent,
    cfg: &R2Config,
    host: &str,
    canonical_uri: &str,
    upload_id: &str,
) {
    let empty_hash = sha256_hex(b"");
    let query_params = [("uploadId", upload_id)];
    let qs = canonical_query_string(&query_params);
    let url = format!("{}{}?{}", cfg.endpoint, canonical_uri, qs);
    let (amz_date, date_stamp) = utc_timestamps();
    let headers = sign_request(
        "DELETE",
        host,
        canonical_uri,
        &query_params,
        &empty_hash,
        &[],
        cfg,
        &amz_date,
        &date_stamp,
    );
    let _ = apply_headers(agent.delete(&url), &headers).call();
}

fn put_empty_object(
    agent: &ureq::Agent,
    cfg: &R2Config,
    host: &str,
    canonical_uri: &str,
) -> Result<(), String> {
    let empty_hash = sha256_hex(b"");
    let (amz_date, date_stamp) = utc_timestamps();
    let headers = sign_request(
        "PUT",
        host,
        canonical_uri,
        &[],
        &empty_hash,
        &[("content-type", "application/octet-stream")],
        cfg,
        &amz_date,
        &date_stamp,
    );
    let url = format!("{}{}", cfg.endpoint, canonical_uri);
    apply_headers(agent.put(&url), &headers)
        .send_bytes(b"")
        .map_err(|e| format!("PutObject failed: {e}"))?;
    Ok(())
}

fn head_object_size(
    agent: &ureq::Agent,
    cfg: &R2Config,
    host: &str,
    canonical_uri: &str,
) -> Result<u64, String> {
    let empty_hash = sha256_hex(b"");
    let (amz_date, date_stamp) = utc_timestamps();
    let headers = sign_request(
        "HEAD",
        host,
        canonical_uri,
        &[],
        &empty_hash,
        &[],
        cfg,
        &amz_date,
        &date_stamp,
    );
    let url = format!("{}{}", cfg.endpoint, canonical_uri);
    let resp = apply_headers(agent.head(&url), &headers)
        .call()
        .map_err(|e| format!("HeadObject failed: {e}"))?;
    let len_str = resp
        .header("Content-Length")
        .or_else(|| resp.header("content-length"))
        .ok_or("Missing Content-Length in HeadObject response")?;
    len_str
        .parse::<u64>()
        .map_err(|e| format!("Invalid Content-Length '{len_str}': {e}"))
}

fn read_exact_or_eof(file: &mut File, buf: &mut [u8]) -> io::Result<usize> {
    let mut total = 0;
    while total < buf.len() {
        match file.read(&mut buf[total..]) {
            Ok(0) => break,
            Ok(n) => total += n,
            Err(ref e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
    Ok(total)
}

fn run() -> Result<bool, String> {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 || args[1] == "--help" || args[1] == "-h" {
        print_help();
        return Ok(true);
    }

    let src = PathBuf::from(&args[1]);
    let key = if args.len() > 2 {
        args[2].clone()
    } else {
        src.file_name()
            .and_then(|n| n.to_str())
            .ok_or("Invalid source file name")?
            .to_string()
    };

    let cfg = load_config()?;
    let host = extract_host(&cfg.endpoint)?;
    let canonical_uri = format!(
        "/{}/{}",
        uri_encode(&cfg.bucket, false),
        uri_encode(key.trim_start_matches('/'), false)
    );

    let mut file = File::open(&src).map_err(|e| format!("Failed to open {}: {e}", src.display()))?;
    let total_size = file
        .metadata()
        .map_err(|e| format!("Failed to stat {}: {e}", src.display()))?
        .len();

    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(30))
        .timeout_read(Duration::from_secs(300))
        .timeout_write(Duration::from_secs(300))
        .build();

    if total_size == 0 {
        put_empty_object(&agent, &cfg, host, &canonical_uri)?;
    } else {
        let upload_id = create_multipart_upload(&agent, &cfg, host, &canonical_uri)?;
        let mut buf = vec![0u8; PART_SIZE];
        let mut part_num = 1usize;
        let mut parts = Vec::new();
        let mut uploaded: u64 = 0;
        let mut last_pct: i64 = -1;

        loop {
            let n = match read_exact_or_eof(&mut file, &mut buf) {
                Ok(n) => n,
                Err(e) => {
                    abort_multipart_upload(&agent, &cfg, host, &canonical_uri, &upload_id);
                    return Err(format!("Failed reading {}: {e}", src.display()));
                }
            };
            if n == 0 {
                break;
            }
            match upload_part_with_retry(
                &agent,
                &cfg,
                host,
                &canonical_uri,
                &upload_id,
                part_num,
                &buf[..n],
            ) {
                Ok(etag) => parts.push((part_num, etag)),
                Err(e) => {
                    abort_multipart_upload(&agent, &cfg, host, &canonical_uri, &upload_id);
                    return Err(e);
                }
            }
            uploaded += n as u64;
            let pct = ((uploaded * 100) / total_size) as i64;
            if pct != last_pct && pct % 5 == 0 {
                last_pct = pct;
                let gib = uploaded as f64 / (1024.0 * 1024.0 * 1024.0);
                println!("{pct}% ({gib:.2} GiB)");
            }
            part_num += 1;
        }

        if let Err(e) =
            complete_multipart_upload(&agent, &cfg, host, &canonical_uri, &upload_id, &parts)
        {
            abort_multipart_upload(&agent, &cfg, host, &canonical_uri, &upload_id);
            return Err(e);
        }
    }

    let remote_size = head_object_size(&agent, &cfg, host, &canonical_uri)?;
    let ok = remote_size == total_size;
    println!(
        "uploaded {key}: {remote_size} bytes, {}",
        if ok { "OK" } else { "SIZE MISMATCH" }
    );
    Ok(ok)
}

fn main() {
    match run() {
        Ok(true) => process::exit(0),
        Ok(false) => process::exit(1),
        Err(e) => {
            eprintln!("error: {e}");
            process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_load_env_parser() {
        let raw = "\n# comment line\nR2_BUCKET = my-bucket \nR2_ENDPOINT=\"https://example.r2.cloudflarestorage.com\"\nR2_KEY='secret'\n";
        let parsed = parse_env_str(raw);
        assert_eq!(parsed.get("R2_BUCKET").map(String::as_str), Some("my-bucket"));
        assert_eq!(
            parsed.get("R2_ENDPOINT").map(String::as_str),
            Some("https://example.r2.cloudflarestorage.com")
        );
        assert_eq!(parsed.get("R2_KEY").map(String::as_str), Some("secret"));
        assert!(!parsed.contains_key("# comment line"));
    }

    #[test]
    fn test_sigv4_canonical_and_signature() {
        let cfg = R2Config {
            endpoint: "https://acct.r2.cloudflarestorage.com".to_string(),
            bucket: "typhon".to_string(),
            access_key_id: "AKIAEXAMPLE".to_string(),
            secret_access_key: "SECRETEXAMPLE".to_string(),
        };
        let payload_hash = sha256_hex(b"hello");
        assert_eq!(
            payload_hash,
            "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"
        );

        let headers = sign_request(
            "PUT",
            "acct.r2.cloudflarestorage.com",
            "/typhon/test.bin",
            &[("partNumber", "1"), ("uploadId", "abc123")],
            &payload_hash,
            &[],
            &cfg,
            "20261220T155607Z",
            "20261220",
        );

        let auth = headers.get("authorization").expect("authorization header");
        assert!(auth.starts_with(
            "AWS4-HMAC-SHA256 Credential=AKIAEXAMPLE/20261220/auto/s3/aws4_request, SignedHeaders=host;x-amz-content-sha256;x-amz-date, Signature="
        ));
        let sig = auth.rsplit("Signature=").next().unwrap();
        assert_eq!(sig.len(), 64);
    }

    #[test]
    fn test_extract_upload_id() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<InitiateMultipartUploadResult>
  <Bucket>typhon</Bucket>
  <Key>image.iso</Key>
  <UploadId>2~abc123XYZ</UploadId>
</InitiateMultipartUploadResult>"#;
        assert_eq!(extract_upload_id(xml).unwrap(), "2~abc123XYZ");
    }

    #[test]
    fn test_build_complete_multipart_xml() {
        let parts = vec![
            (1, "\"etag1\"".to_string()),
            (2, "\"etag2\"".to_string()),
        ];
        let xml = build_complete_multipart_xml(&parts);
        assert_eq!(
            xml,
            "<CompleteMultipartUpload><Part><PartNumber>1</PartNumber><ETag>\"etag1\"</ETag></Part><Part><PartNumber>2</PartNumber><ETag>\"etag2\"</ETag></Part></CompleteMultipartUpload>"
        );
    }
}
