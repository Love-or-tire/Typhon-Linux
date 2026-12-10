use std::collections::{HashMap, HashSet};
use std::os::fd::AsRawFd;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::*;
use x11rb::protocol::Event;
use x11rb::wrapper::ConnectionExt as _;

static RUNNING: AtomicBool = AtomicBool::new(true);
static WAKEUP_W: AtomicI32 = AtomicI32::new(-1);

extern "C" fn handle_signal(_sig: libc::c_int) {
    RUNNING.store(false, Ordering::SeqCst);
    let fd = WAKEUP_W.load(Ordering::SeqCst);
    if fd >= 0 {
        let b: u8 = 1;
        unsafe {
            libc::write(fd, &b as *const u8 as *const libc::c_void, 1);
        }
    }
}

struct Atoms {
    net_client_list: Atom,
    net_wm_window_type: Atom,
    net_wm_window_type_normal: Atom,
    net_wm_state: Atom,
    net_wm_state_fullscreen: Atom,
    motif_wm_hints: Atom,
    gtk_frame_extents: Atom,
    wm_class: Atom,
    wm_transient_for: Atom,
}

impl Atoms {
    fn intern(conn: &impl Connection) -> Result<Self, Box<dyn std::error::Error>> {
        let get = |name: &[u8]| -> Result<Atom, Box<dyn std::error::Error>> {
            Ok(conn.intern_atom(false, name)?.reply()?.atom)
        };
        Ok(Self {
            net_client_list: get(b"_NET_CLIENT_LIST")?,
            net_wm_window_type: get(b"_NET_WM_WINDOW_TYPE")?,
            net_wm_window_type_normal: get(b"_NET_WM_WINDOW_TYPE_NORMAL")?,
            net_wm_state: get(b"_NET_WM_STATE")?,
            net_wm_state_fullscreen: get(b"_NET_WM_STATE_FULLSCREEN")?,
            motif_wm_hints: get(b"_MOTIF_WM_HINTS")?,
            gtk_frame_extents: get(b"_GTK_FRAME_EXTENTS")?,
            wm_class: get(b"WM_CLASS")?,
            wm_transient_for: get(b"WM_TRANSIENT_FOR")?,
        })
    }
}

fn get_prop_u32(conn: &impl Connection, win: Window, atom: Atom) -> Option<Vec<u32>> {
    let reply = conn
        .get_property(false, win, atom, AtomEnum::ANY, 0, 1024)
        .ok()?
        .reply()
        .ok()?;
    if reply.type_ == x11rb::NONE || reply.value.is_empty() {
        return None;
    }
    reply.value32().map(|it| it.collect())
}

fn get_wm_class(conn: &impl Connection, win: Window, atom: Atom) -> Vec<String> {
    let Ok(cookie) = conn.get_property(false, win, atom, AtomEnum::STRING, 0, 256) else {
        return Vec::new();
    };
    let Ok(reply) = cookie.reply() else {
        return Vec::new();
    };
    if reply.type_ == x11rb::NONE || reply.value.is_empty() {
        return Vec::new();
    }
    reply
        .value
        .split(|&b| b == 0)
        .filter(|s| !s.is_empty())
        .map(|s| String::from_utf8_lossy(s).into_owned())
        .collect()
}

fn has_prop(conn: &impl Connection, win: Window, atom: Atom) -> bool {
    conn.get_property(false, win, atom, AtomEnum::ANY, 0, 1)
        .ok()
        .and_then(|c| c.reply().ok())
        .map(|r| r.type_ != x11rb::NONE)
        .unwrap_or(false)
}

fn subscribe_window(conn: &impl Connection, win: Window, subscribed: &mut HashSet<Window>) {
    if subscribed.insert(win) {
        let aux = ChangeWindowAttributesAux::new().event_mask(EventMask::PROPERTY_CHANGE);
        let _ = conn.change_window_attributes(win, &aux);
    }
}

fn inspect(
    conn: &impl Connection,
    win: Window,
    atoms: &Atoms,
    saved: &mut HashMap<Window, Vec<u32>>,
    subscribed: &mut HashSet<Window>,
) {
    let cls = get_wm_class(conn, win, atoms.wm_class);
    if cls
        .iter()
        .any(|c| c.to_ascii_lowercase().contains("antigravity"))
    {
        return;
    }
    if cls.iter().any(|c| c.eq_ignore_ascii_case("zalo")) {
        return;
    }
    let is_claude = cls
        .get(1)
        .map(|c| c.eq_ignore_ascii_case("com.anthropic.claude"))
        .unwrap_or(false);

    let Ok(attr_cookie) = conn.get_window_attributes(win) else {
        return;
    };
    let Ok(attrs) = attr_cookie.reply() else {
        return;
    };
    if attrs.override_redirect || has_prop(conn, win, atoms.wm_transient_for) {
        return;
    }

    if let Some(types) = get_prop_u32(conn, win, atoms.net_wm_window_type) {
        if !types.contains(&atoms.net_wm_window_type_normal) {
            return;
        }
    }

    if has_prop(conn, win, atoms.gtk_frame_extents) {
        if !is_claude {
            return;
        }
        subscribe_window(conn, win, subscribed);
        let _ = conn.delete_property(win, atoms.gtk_frame_extents);
    }

    if let Some(states) = get_prop_u32(conn, win, atoms.net_wm_state) {
        if states.contains(&atoms.net_wm_state_fullscreen) {
            return;
        }
    }

    let Some(hints) = get_prop_u32(conn, win, atoms.motif_wm_hints) else {
        subscribe_window(conn, win, subscribed);
        return;
    };

    if hints.len() != 5 || (hints[0] & 2) == 0 {
        return;
    }

    if (hints[2] & 1) != 0 {
        if saved.contains_key(&win) || is_claude {
            subscribe_window(conn, win, subscribed);
        }
        return;
    }

    subscribe_window(conn, win, subscribed);
    let wanted = vec![hints[0], hints[1], 1, hints[3], hints[4]];
    if hints == wanted {
        return;
    }
    saved.entry(win).or_insert(hints);
    if conn
        .change_property32(
            PropMode::REPLACE,
            win,
            atoms.motif_wm_hints,
            atoms.motif_wm_hints,
            &wanted,
        )
        .is_ok()
    {
        let _ = conn.flush();
        eprintln!("Native frame enabled: {:?} {:#x}", cls, win);
    }
}

fn scan(
    conn: &impl Connection,
    root: Window,
    atoms: &Atoms,
    saved: &mut HashMap<Window, Vec<u32>>,
    watched: &mut HashSet<Window>,
    subscribed: &mut HashSet<Window>,
) {
    let live: HashSet<Window> = get_prop_u32(conn, root, atoms.net_client_list)
        .unwrap_or_default()
        .into_iter()
        .collect();

    for wid in watched.difference(&live) {
        saved.remove(wid);
        subscribed.remove(wid);
    }
    for &wid in live.difference(watched) {
        inspect(conn, wid, atoms, saved, subscribed);
    }
    watched.clear();
    watched.extend(live);
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let once = std::env::args().any(|a| a == "--once");

    let mut fds = [0i32; 2];
    if unsafe { libc::pipe(fds.as_mut_ptr()) } != 0 {
        return Err("Failed to create wakeup pipe".into());
    }
    let (wakeup_r, wakeup_w) = (fds[0], fds[1]);
    unsafe {
        libc::fcntl(wakeup_r, libc::F_SETFL, libc::O_NONBLOCK);
        libc::fcntl(wakeup_w, libc::F_SETFL, libc::O_NONBLOCK);
    }
    WAKEUP_W.store(wakeup_w, Ordering::SeqCst);

    unsafe {
        libc::signal(
            libc::SIGTERM,
            handle_signal as *const () as libc::sighandler_t,
        );
        libc::signal(
            libc::SIGINT,
            handle_signal as *const () as libc::sighandler_t,
        );
    }

    let (conn, screen_num) = x11rb::connect(None)?;
    let root = conn.setup().roots[screen_num].root;
    let atoms = Atoms::intern(&conn)?;

    let mut saved: HashMap<Window, Vec<u32>> = HashMap::new();
    let mut watched: HashSet<Window> = HashSet::new();
    let mut subscribed: HashSet<Window> = HashSet::new();

    let aux = ChangeWindowAttributesAux::new().event_mask(EventMask::PROPERTY_CHANGE);
    conn.change_window_attributes(root, &aux)?;
    scan(
        &conn,
        root,
        &atoms,
        &mut saved,
        &mut watched,
        &mut subscribed,
    );
    conn.flush()?;
    eprintln!(
        "Selective zero-polling frame guard ready (Rust); watching {}/{} windows",
        subscribed.len(),
        watched.len()
    );

    if !once {
        let xfd = conn.stream().as_raw_fd();
        let mut pfds = [
            libc::pollfd {
                fd: xfd,
                events: libc::POLLIN,
                revents: 0,
            },
            libc::pollfd {
                fd: wakeup_r,
                events: libc::POLLIN,
                revents: 0,
            },
        ];

        while RUNNING.load(Ordering::SeqCst) {
            loop {
                match conn.poll_for_event() {
                    Ok(Some(Event::PropertyNotify(ev))) => {
                        if ev.window == root && ev.atom == atoms.net_client_list {
                            scan(
                                &conn,
                                root,
                                &atoms,
                                &mut saved,
                                &mut watched,
                                &mut subscribed,
                            );
                        } else if subscribed.contains(&ev.window)
                            && (ev.atom == atoms.motif_wm_hints
                                || ev.atom == atoms.gtk_frame_extents
                                || ev.atom == atoms.net_wm_state
                                || ev.atom == atoms.net_wm_window_type)
                        {
                            inspect(&conn, ev.window, &atoms, &mut saved, &mut subscribed);
                        }
                    }
                    Ok(Some(_)) => {}
                    Ok(None) => break,
                    Err(_) => {
                        RUNNING.store(false, Ordering::SeqCst);
                        break;
                    }
                }
            }
            if !RUNNING.load(Ordering::SeqCst) {
                break;
            }
            let _ = conn.flush();
            let ret = unsafe { libc::poll(pfds.as_mut_ptr(), 2, -1) };
            if ret < 0 {
                let err = std::io::Error::last_os_error();
                if err.raw_os_error() == Some(libc::EINTR) {
                    continue;
                }
                break;
            }
        }
    }

    // Restore original _MOTIF_WM_HINTS on clean exit
    for (wid, hints) in &saved {
        if get_prop_u32(&conn, *wid, atoms.motif_wm_hints).as_ref() != Some(hints) {
            let _ = conn.change_property32(
                PropMode::REPLACE,
                *wid,
                atoms.motif_wm_hints,
                atoms.motif_wm_hints,
                hints,
            );
        }
    }
    if let Ok(c) = conn.get_input_focus() {
        let _ = c.reply();
    }
    unsafe {
        libc::close(wakeup_r);
        libc::close(wakeup_w);
    }
    Ok(())
}
