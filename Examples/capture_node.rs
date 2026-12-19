//! Disposable loopback fixture for client integration. No filesystem, device or output sink.
use schema_rs::{engine::Command, model::Project, runtime::EngineSession};
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    time::{Duration, Instant},
};

fn supported(c: &Command) -> bool {
    match c {
        Command::Batch { commands } => commands.iter().all(supported),
        Command::AddFixture { .. }
        | Command::RemoveFixture { .. }
        | Command::SetFixture { .. }
        | Command::SetDimming { .. }
        | Command::ApplyContent { .. }
        | Command::UpsertDmxModel { .. }
        | Command::RemoveDmxModel { .. } => true,
        _ => false,
    }
}

fn respond(socket: &mut TcpStream, status: u16, body: String, origin: &str) -> std::io::Result<()> {
    write!(
        socket,
        "HTTP/1.1 {status} {}\r\nConnection: close\r\nContent-Type: application/json\r\nCache-Control: no-store\r\nAccess-Control-Allow-Origin: {origin}\r\nAccess-Control-Allow-Headers: Content-Type\r\nAccess-Control-Allow-Methods: GET, POST, OPTIONS\r\nContent-Length: {}\r\n\r\n{}",
        if status == 200 { "OK" } else { "Error" },
        body.len(),
        body
    )
}
pub(crate) fn serve(
    mut socket: TcpStream,
    host: &str,
    origin: &str,
    session: &mut EngineSession,
) -> std::io::Result<()> {
    socket.set_nonblocking(false)?;
    socket.set_read_timeout(Some(Duration::from_secs(2)))?;
    socket.set_write_timeout(Some(Duration::from_secs(2)))?;
    let mut input = BufReader::new((&mut socket).take(16 * 1024 * 1024 + 8192));
    let mut line = String::new();
    input.read_line(&mut line)?;
    let mut parts = line.split_whitespace();
    let route = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    let mut length = 0;
    let mut valid_host = false;
    let mut json_body = false;
    for header in input.by_ref().lines() {
        let header = header?;
        if header.is_empty() {
            break;
        }
        let Some((key, val)) = header.split_once(':') else {
            return Ok(());
        };
        let val = val.trim();
        match key.to_ascii_lowercase().as_str() {
            "content-length" => length = val.parse().unwrap_or(usize::MAX),
            "content-type" => json_body = val.starts_with("application/json"),
            "host" => valid_host = val == host,
            "origin" if val != origin => return Ok(()),
            _ => {}
        }
    }
    if !valid_host || length > 16 * 1024 * 1024 {
        return Ok(());
    }
    let (status,body)=match route{
        ("OPTIONS","/api/command")=>(200,"{}".into()),
        ("GET","/api/capabilities")=>(200,json!({"execution":"capture-test","scene_editing":true,"network_output":false,"usb_output":false}).to_string()),
        ("GET","/api/state")=>(200,serde_json::to_string(&session.publication()).unwrap()),
        ("GET","/api/state/compact")=>(200,serde_json::to_string(&session.publication().compact()).unwrap()),
        ("POST","/api/command") if json_body=>{
            let mut bytes=vec![0;length];input.read_exact(&mut bytes)?;
            let v=serde_json::from_slice::<Value>(&bytes).unwrap_or_default();
            match (v["expected_revision"].as_u64(),serde_json::from_value::<Command>(v["command"].clone())){
                (Some(rev),Ok(command)) if supported(&command)=>{
                    if session.publication().snapshot.revision!=rev{(409,"{}".into())}
                    else {match session.command(command,Some(rev)){
                        Ok(id)=>(200,json!({"revision":id}).to_string()),
                        Err(_)=>(422,"{}".into())
                    }}
                }
                _=>(400,"{}".into())
            }
        }
        _=>(404,"{}".into())
    };
    respond(&mut socket, status, body, origin)
}

fn main() {
    let mut args = std::env::args().skip(1);
    let port = args.next().unwrap_or("8753".into()).parse::<u16>().unwrap();
    let ui = args.next().unwrap_or("8751".into()).parse::<u16>().unwrap();
    let origin = format!("http://127.0.0.1:{ui}");
    let listener = TcpListener::bind(("127.0.0.1", port)).unwrap();
    let host = listener.local_addr().unwrap().to_string();
    listener.set_nonblocking(true).unwrap();
    let mut p: Project = serde_json::from_str(include_str!("../assets/matrix-seed.json")).unwrap();
    p.name = "Orbit · Capture node".into();
    p.output.enabled = false;
    let mut session = EngineSession::new(p).unwrap();
    let mut last = Instant::now();
    session.advance(0.01).unwrap();
    println!("http://{host}");
    loop {
        if last.elapsed() >= Duration::from_millis(16) {
            session
                .advance(last.elapsed().as_secs_f64().min(0.25))
                .unwrap();
            last = Instant::now();
        }
        if let Ok((s, _)) = listener.accept() {
            let _ = serve(s, &host, &origin, &mut session);
        } else {
            std::thread::sleep(Duration::from_millis(3))
        }
    }
}
