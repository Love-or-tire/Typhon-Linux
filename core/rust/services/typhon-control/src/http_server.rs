use std::net::SocketAddr;
use std::sync::Arc;
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Request, Response, StatusCode, Body};
use tokio::net::TcpListener;
use tokio::sync::Mutex;

pub struct HttpServerState {
    pub device_token: String,
    pub device_id: String,
}

pub async fn start_http_server(addr: SocketAddr, state: Arc<HttpServerState>) -> anyhow::Result<()> {
    let listener = TcpListener::bind(&addr).await?;
    tracing::info!("HTTP server listening on http://{}", addr);

    loop {
        let (socket, _) = listener.accept().await?;
        let state = state.clone();

        tokio::task::spawn(async move {
            if let Err(e) = http1::Builder::new()
                .serve_connection(socket, service_fn(move |req| handle_request(req, state.clone())))
                .await
            {
                tracing::error!("HTTP handler error: {}", e);
            }
        });
    }
}

async fn handle_request(
    req: Request<hyper::body::Incoming>,
    state: Arc<HttpServerState>,
) -> Result<Response<Body>, hyper::Error> {
    match (req.method(), req.uri().path()) {
        (hyper::Method::GET, "/") => {
            let html = include_str!("../../web/index.html");
            Ok(Response::builder()
                .status(StatusCode::OK)
                .header("content-type", "text/html; charset=utf-8")
                .body(Body::from(html))
                .unwrap())
        }
        (hyper::Method::GET, "/api/config") => {
            let config = serde_json::json!({
                "device_id": state.device_id,
                "device_token": state.device_token,
                "ws_url": "ws://10.0.0.1:9000",
                "tunnel_host": "10.0.0.1"
            });
            Ok(Response::builder()
                .status(StatusCode::OK)
                .header("content-type", "application/json")
                .body(Body::from(config.to_string()))
                .unwrap())
        }
        (hyper::Method::GET, "/api/qr") => {
            let qr_data = format!(
                "typhon-control://10.0.0.1:9000?token={}&device={}",
                state.device_token, state.device_id
            );

            match generate_qr(&qr_data) {
                Ok(png_bytes) => {
                    Ok(Response::builder()
                        .status(StatusCode::OK)
                        .header("content-type", "image/png")
                        .header("cache-control", "no-store, no-cache, must-revalidate")
                        .body(Body::from(png_bytes))
                        .unwrap())
                }
                Err(_) => {
                    Ok(Response::builder()
                        .status(StatusCode::INTERNAL_SERVER_ERROR)
                        .body(Body::from("QR generation failed"))
                        .unwrap())
                }
            }
        }
        _ => {
            Ok(Response::builder()
                .status(StatusCode::NOT_FOUND)
                .body(Body::from("404 Not Found"))
                .unwrap())
        }
    }
}

fn generate_qr(data: &str) -> anyhow::Result<Vec<u8>> {
    use image::ImageBuffer;
    use qrcode::QrCode;

    let code = QrCode::new(data)?;
    let image = code.render::<image::Rgb<u8>>()
        .min_dimensions(200, 200)
        .build();

    let mut png_data = Vec::new();
    image.write_to(&mut std::io::Cursor::new(&mut png_data), image::ImageFormat::Png)?;

    Ok(png_data)
}
