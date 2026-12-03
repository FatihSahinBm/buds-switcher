use std::net::UdpSocket;
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

use tiny_http::{Header, Method, Response, Server, StatusCode};

use crate::a2dp_sink::A2dpSinkController;
use crate::battery::DetailedBattery;
use crate::bluetooth::{connect_buds, disconnect_buds, get_bt_status, toggle_buds};

#[allow(dead_code)]
pub fn detect_local_ip() -> String {
    if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
        if sock.connect("8.8.8.8:80").is_ok() {
            if let Ok(addr) = sock.local_addr() {
                return addr.ip().to_string();
            }
        }
    }
    "127.0.0.1".to_string()
}

fn json_escape(input: &str) -> String {
    input
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\r', "")
}

fn is_authorized(req: &tiny_http::Request, expected_token: &str) -> bool {
    for h in req.headers() {
        let key = h.field.as_str().as_str();
        let val = h.value.as_str().trim();
        if key.eq_ignore_ascii_case("Authorization") {
            if let Some(token) = val
                .strip_prefix("Bearer ")
                .or_else(|| val.strip_prefix("bearer "))
            {
                if token.trim() == expected_token {
                    return true;
                }
            }
        } else if key.eq_ignore_ascii_case("X-Auth-Token") && val == expected_token {
            return true;
        }
    }

    if let Some((_, query)) = req.url().split_once('?') {
        for pair in query.split('&') {
            if let Some((k, v)) = pair.split_once('=') {
                if k == "token" && v == expected_token {
                    return true;
                }
            }
        }
    }

    false
}

fn json_response(status: u16, body: String) -> Response<std::io::Cursor<Vec<u8>>> {
    let header = Header::from_bytes(
        &b"Content-Type"[..],
        &b"application/json; charset=utf-8"[..],
    )
    .unwrap();
    Response::from_string(body)
        .with_status_code(StatusCode(status))
        .with_header(header)
}

pub fn start_http_server(
    bt_lock: Arc<Mutex<()>>,
    selected_mac: Arc<Mutex<Option<String>>>,
    hfp_enabled: Arc<AtomicBool>,
    ui_refresh_flag: Arc<AtomicBool>,
    sink: Arc<A2dpSinkController>,
    shared_battery: Arc<Mutex<DetailedBattery>>,
    start_port: u16,
    active_port: Arc<AtomicU16>,
    auth_token: String,
) {
    let mut bound: Option<(Server, u16)> = None;
    for port in start_port..(start_port.saturating_add(10)) {
        let addr = format!("0.0.0.0:{port}");
        if let Ok(s) = Server::http(&addr) {
            bound = Some((s, port));
            break;
        }
    }

    let (server, port) = match bound {
        Some(v) => v,
        None => return,
    };
    active_port.store(port, Ordering::Release);

    thread::spawn(move || {
        for request in server.incoming_requests() {
            if !is_authorized(&request, &auth_token) {
                let _ = request.respond(json_response(
                    401,
                    r#"{"ok":false,"error":"Yetkisiz erisim: gecersiz veya eksik token"}"#
                        .to_string(),
                ));
                continue;
            }

            let path = request.url().split('?').next().unwrap_or("/");
            let method = request.method();
            let use_hfp = hfp_enabled.load(Ordering::Relaxed);
            let pref_mac = selected_mac.lock().unwrap().clone();

            let response = match (method, path) {
                (&Method::Get | &Method::Post, "/status") => {
                    let st = get_bt_status(&bt_lock, pref_mac.as_deref());
                    let sink_st = sink.snapshot();
                    let det = *shared_battery.lock().unwrap();
                    let opt_json = |v: Option<u8>| -> String {
                        v.map(|n| n.to_string()).unwrap_or_else(|| "null".to_string())
                    };
                    let body = format!(
                        r#"{{"ok":true,"found":{},"name":"{}","mac":"{}","connected":{},"battery":{},"left":{},"right":{},"case":{},"hfp":{},"multipoint":{},"phone":"{}"}}"#,
                        st.found,
                        json_escape(&st.name),
                        json_escape(&st.mac),
                        st.connected,
                        opt_json(st.battery.or(det.single)),
                        opt_json(det.left),
                        opt_json(det.right),
                        opt_json(det.case_bat),
                        use_hfp,
                        sink_st.active,
                        json_escape(&sink_st.selected_name())
                    );
                    json_response(200, body)
                }
                (&Method::Get | &Method::Post, "/connect") => {
                    let res = connect_buds(&bt_lock, pref_mac.as_deref(), use_hfp);
                    ui_refresh_flag.store(true, Ordering::Release);
                    match res {
                        Ok(msg) => json_response(
                            200,
                            format!(
                                r#"{{"ok":true,"connected":true,"message":"{}"}}"#,
                                json_escape(&msg)
                            ),
                        ),
                        Err(err) => json_response(
                            500,
                            format!(
                                r#"{{"ok":false,"connected":false,"error":"{}"}}"#,
                                json_escape(&err)
                            ),
                        ),
                    }
                }
                (&Method::Get | &Method::Post, "/disconnect") => {
                    let res = disconnect_buds(&bt_lock, pref_mac.as_deref());
                    ui_refresh_flag.store(true, Ordering::Release);
                    match res {
                        Ok(msg) => json_response(
                            200,
                            format!(
                                r#"{{"ok":true,"connected":false,"message":"{}"}}"#,
                                json_escape(&msg)
                            ),
                        ),
                        Err(err) => json_response(
                            500,
                            format!(r#"{{"ok":false,"error":"{}"}}"#, json_escape(&err)),
                        ),
                    }
                }
                (&Method::Get | &Method::Post, "/toggle") => {
                    let res = toggle_buds(&bt_lock, pref_mac.as_deref(), use_hfp);
                    ui_refresh_flag.store(true, Ordering::Release);
                    match res {
                        Ok((connected, msg)) => json_response(
                            200,
                            format!(
                                r#"{{"ok":true,"connected":{},"message":"{}"}}"#,
                                connected,
                                json_escape(&msg)
                            ),
                        ),
                        Err(err) => json_response(
                            500,
                            format!(r#"{{"ok":false,"error":"{}"}}"#, json_escape(&err)),
                        ),
                    }
                }
                (&Method::Get | &Method::Post, "/sink/toggle") => {
                    sink.toggle();
                    ui_refresh_flag.store(true, Ordering::Release);
                    json_response(
                        200,
                        r#"{"ok":true,"message":"Sanal Multipoint degistirildi"}"#.to_string(),
                    )
                }
                _ => json_response(
                    404,
                    r#"{"ok":false,"error":"Gecersiz uc nokta"}"#.to_string(),
                ),
            };

            let _ = request.respond(response);
        }
    });
}
