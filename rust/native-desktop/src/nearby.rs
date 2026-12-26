//! Nearby session bound to one desktop project and one returned revision.
use axum::{
    body::{to_bytes, Body},
    extract::{Path as RoutePath, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Router,
};
use axum_server::{tls_rustls::RustlsConfig, Handle};
use clipcaptionai_native::{companion, project::Project};
use futures_util::stream;
use sha2::{Digest, Sha256};
use std::{
    io::{self, Write},
    net::{Ipv4Addr, SocketAddrV4, TcpListener},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Duration,
};
use subtle::ConstantTimeEq;
use tokio::{fs::File, io::AsyncReadExt, sync::Mutex};

const SESSION_LEASE: Duration = Duration::from_secs(600);
const MAX_RETURN_BYTES: usize = 8 * 1024 * 1024;

struct Session {
    token: String,
    project: Project,
    output: PathBuf,
    bundle: PathBuf,
    proxy_count: usize,
    returned: Mutex<bool>,
    stop: Arc<AtomicBool>,
    handle: Handle,
}

pub fn run(project: Project, output: PathBuf, address: &str) -> Result<(), String> {
    run_session(
        project,
        output,
        address,
        Arc::new(AtomicBool::new(false)),
        |invitation, qr| {
            let mut stdout = io::stdout().lock();
            writeln!(
                stdout,
                "Scan this private invitation from Companion. It expires in ten minutes."
            )
            .and_then(|()| {
                writeln!(
                    stdout,
                    "{}",
                    qr.render::<qrcode::render::unicode::Dense1x2>().build()
                )
            })
            .and_then(|()| writeln!(stdout, "{invitation}"))
            .and_then(|()| stdout.flush())
            .map_err(|error| error.to_string())
        },
    )?;
    println!("Returned desktop project saved.");
    Ok(())
}

pub fn run_session(
    project: Project,
    output: PathBuf,
    address: &str,
    stop: Arc<AtomicBool>,
    on_invite: impl FnOnce(&str, &qrcode::QrCode) -> Result<(), String>,
) -> Result<(), String> {
    let address: Ipv4Addr = address
        .parse()
        .map_err(|_| "Enter a private IPv4 address assigned to this desktop.")?;
    if !(address.is_private() || address.is_loopback()) {
        return Err("Companion pairing requires a private or loopback IPv4 address.".into());
    }
    if output.symlink_metadata().is_ok() {
        return Err("The return project already exists. Choose a new snapshot path.".into());
    }
    let staging = tempfile::tempdir().map_err(|error| error.to_string())?;
    let bundle = staging.path().join("bundle");
    companion::export_media_cancellable(&project, &bundle, &stop)?;
    check_cancelled(&stop)?;
    tokio::runtime::Runtime::new()
        .map_err(|error| error.to_string())?
        .block_on(serve(project, output, address, bundle, stop, on_invite))
}

async fn serve(
    project: Project,
    output: PathBuf,
    address: Ipv4Addr,
    bundle: PathBuf,
    stop: Arc<AtomicBool>,
    on_invite: impl FnOnce(&str, &qrcode::QrCode) -> Result<(), String>,
) -> Result<(), String> {
    let listener = TcpListener::bind(SocketAddrV4::new(address, 0))
        .map_err(|error| format!("Open nearby listener: {error}"))?;
    let endpoint = listener.local_addr().map_err(|error| error.to_string())?;
    let key = rcgen::generate_simple_self_signed(vec![address.to_string()])
        .map_err(|error| error.to_string())?;
    let fingerprint = format!("{:x}", Sha256::digest(key.cert.der()));
    use rustls::pki_types::PrivatePkcs8KeyDer;
    let config = rustls::ServerConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .and_then(|builder| {
        builder.with_no_client_auth().with_single_cert(
            vec![key.cert.der().clone()],
            PrivatePkcs8KeyDer::from(key.signing_key.serialize_der()).into(),
        )
    })
    .map_err(|error| format!("Set up nearby TLS: {error}"))?;
    let config = RustlsConfig::from_config(Arc::new(config));
    let mut random = [0_u8; 32];
    getrandom::fill(&mut random).map_err(|error| format!("Create nearby invitation: {error}"))?;
    let token: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
    let invitation =
        format!("clipcaptionai://pair?v=1&host={endpoint}&cert={fingerprint}&token={token}");
    let qr = qrcode::QrCode::new(invitation.as_bytes()).map_err(|error| error.to_string())?;
    let handle = Handle::new();
    let session = Arc::new(Session {
        token,
        proxy_count: project.selects.len(),
        project,
        output,
        bundle,
        returned: Mutex::new(false),
        stop: stop.clone(),
        handle: handle.clone(),
    });
    let router = Router::new()
        .route("/timeline", get(timeline))
        .route("/proxy/{id}", get(proxy))
        .route("/return", post(receive))
        .with_state(session.clone());
    check_cancelled(&stop)?;
    on_invite(&invitation, &qr)?;
    let deadline = handle.clone();
    let cancel = stop.clone();
    let timer = tokio::spawn(async move {
        let end = tokio::time::Instant::now() + SESSION_LEASE;
        loop {
            if cancel.load(Ordering::Relaxed) || tokio::time::Instant::now() >= end {
                cancel.store(true, Ordering::Relaxed);
                deadline.shutdown();
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    });
    let result = axum_server::from_tcp_rustls(listener, config)
        .handle(handle)
        .serve(router.into_make_service())
        .await;
    timer.abort();
    result.map_err(|error| format!("Nearby session failed: {error}"))?;
    if *session.returned.lock().await {
        Ok(())
    } else {
        Err("Nearby session ended without an accepted return.".into())
    }
}

fn check_cancelled(stop: &AtomicBool) -> Result<(), String> {
    if stop.load(Ordering::Relaxed) {
        return Err("Nearby session stopped.".into());
    }
    Ok(())
}

fn authorized(session: &Session, headers: &HeaderMap) -> bool {
    if session.stop.load(Ordering::Relaxed) {
        return false;
    }
    headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .is_some_and(|value| bool::from(value.as_bytes().ct_eq(session.token.as_bytes())))
}

async fn timeline(State(session): State<Arc<Session>>, headers: HeaderMap) -> Response {
    if !authorized(&session, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    asset(&session.bundle.join("timeline.json"), "application/json").await
}

async fn proxy(
    State(session): State<Arc<Session>>,
    RoutePath(id): RoutePath<usize>,
    headers: HeaderMap,
) -> Response {
    if !authorized(&session, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if !(1..=session.proxy_count).contains(&id) {
        return StatusCode::NOT_FOUND.into_response();
    }
    asset(
        &session.bundle.join(format!("clip-{id:03}.mp4")),
        "video/mp4",
    )
    .await
}

async fn asset(path: &Path, content_type: &'static str) -> Response {
    let Ok(file) = File::open(path).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Ok(metadata) = file.metadata().await else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let bytes = stream::try_unfold(file, |mut file| async move {
        let mut buffer = vec![0; 64 * 1024];
        let count = file.read(&mut buffer).await?;
        if count == 0 {
            return Ok::<_, io::Error>(None);
        }
        buffer.truncate(count);
        Ok(Some((buffer, file)))
    });
    (
        [
            (header::CONTENT_TYPE, content_type.into()),
            (header::CONTENT_LENGTH, metadata.len().to_string()),
            (header::CACHE_CONTROL, "no-store".into()),
        ],
        Body::from_stream(bytes),
    )
        .into_response()
}

async fn receive(
    State(session): State<Arc<Session>>,
    headers: HeaderMap,
    payload: Body,
) -> Response {
    if !authorized(&session, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        != Some("application/json")
    {
        return StatusCode::UNSUPPORTED_MEDIA_TYPE.into_response();
    }
    let Ok(mut received) = session.returned.try_lock() else {
        return StatusCode::CONFLICT.into_response();
    };
    if *received {
        return StatusCode::CONFLICT.into_response();
    }
    let Ok(payload) = to_bytes(payload, MAX_RETURN_BYTES).await else {
        return StatusCode::PAYLOAD_TOO_LARGE.into_response();
    };
    let copy = session.clone();
    let result = tokio::task::spawn_blocking(move || {
        let mut file = tempfile::NamedTempFile::new().map_err(|error| error.to_string())?;
        file.write_all(&payload)
            .map_err(|error| error.to_string())?;
        let mut project = copy.project.clone();
        companion::apply(&mut project, file.path())?;
        check_cancelled(&copy.stop)?;
        project.save(&copy.output)
    })
    .await;
    match result {
        Ok(Ok(())) => {
            *received = true;
            session
                .handle
                .graceful_shutdown(Some(Duration::from_secs(2)));
            StatusCode::NO_CONTENT.into_response()
        }
        Ok(Err(error)) => {
            eprintln!("Companion return rejected: {error}");
            (
                StatusCode::UNPROCESSABLE_ENTITY,
                "Desktop rejected the return. Check the desktop session.",
            )
                .into_response()
        }
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}
