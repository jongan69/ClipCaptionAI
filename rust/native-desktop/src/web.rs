use axum::{
    body::{Body, Bytes},
    extract::{Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Router,
};
use clipcaptionai_native::{media::ExportSource, project::MAX_CLIP_MS};
use futures_util::{stream, StreamExt};
use std::{collections::HashMap, io, sync::Arc, time::Duration};
use tokio::{
    fs::File,
    io::{AsyncReadExt, AsyncWriteExt},
    sync::Semaphore,
};

const HOST: &str = "127.0.0.1:3498";
const ORIGIN: &str = "http://127.0.0.1:3498";
const MAX_UPLOAD: usize = 128 * 1024 * 1024;
type WebResult<T> = Result<T, (StatusCode, String)>;

pub(crate) fn run() -> Result<(), String> {
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|error| format!("Start local web runtime: {error}"))?
        .block_on(async {
            let listener = tokio::net::TcpListener::bind(HOST)
                .await
                .map_err(|error| format!("Open {ORIGIN}: {error}"))?;
            let app = Router::new()
                .route(
                    "/",
                    get(|headers: HeaderMap| async move {
                        asset(
                            &headers,
                            "text/html; charset=utf-8",
                            include_str!("../web/index.html"),
                        )
                    }),
                )
                .route(
                    "/app.js",
                    get(|headers: HeaderMap| async move {
                        asset(
                            &headers,
                            "text/javascript; charset=utf-8",
                            include_str!("../web/app.js"),
                        )
                    }),
                )
                .route(
                    "/style.css",
                    get(|headers: HeaderMap| async move {
                        asset(
                            &headers,
                            "text/css; charset=utf-8",
                            include_str!("../web/style.css"),
                        )
                    }),
                )
                .route("/api/export", post(export))
                .with_state(Arc::new(Semaphore::new(1)));
            println!("ClipCaptionAI is listening at {ORIGIN}");
            axum::serve(listener, app)
                .await
                .map_err(|error| format!("Run local web service: {error}"))
        })
}

fn asset(headers: &HeaderMap, kind: &'static str, body: &'static str) -> WebResult<Response> {
    require_header(headers, header::HOST, HOST)?;
    Ok((
        [
            (header::CONTENT_TYPE, kind),
            (header::CACHE_CONTROL, "no-store"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            (
                header::CONTENT_SECURITY_POLICY,
                "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; media-src blob:; img-src 'self' blob:; base-uri 'none'; frame-ancestors 'none'; form-action 'none'",
            ),
        ],
        body,
    ).into_response())
}

fn require_header(headers: &HeaderMap, name: header::HeaderName, expected: &str) -> WebResult<()> {
    let mut values = headers.get_all(name).iter();
    if values
        .next()
        .is_none_or(|value| value.as_bytes() != expected.as_bytes())
        || values.next().is_some()
    {
        return Err(problem(
            StatusCode::FORBIDDEN,
            "This request did not come from the local workbench.",
        ));
    }
    Ok(())
}

fn problem(status: StatusCode, message: &str) -> (StatusCode, String) {
    (status, message.into())
}

fn disk_error(_: io::Error) -> (StatusCode, String) {
    problem(
        StatusCode::INTERNAL_SERVER_ERROR,
        "Could not prepare temporary media.",
    )
}

async fn export(
    State(slot): State<Arc<Semaphore>>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
    body: Body,
) -> WebResult<Response> {
    require_header(&headers, header::HOST, HOST)?;
    require_header(&headers, header::ORIGIN, ORIGIN)?;
    let timestamp = |key| {
        query
            .get(key)
            .and_then(|value| value.parse::<u64>().ok())
            .ok_or_else(|| {
                problem(
                    StatusCode::BAD_REQUEST,
                    "Enter valid start and end milliseconds.",
                )
            })
    };
    let start = timestamp("start_ms")?;
    let end = timestamp("end_ms")?;
    if start >= end || end - start > MAX_CLIP_MS {
        return Err(problem(
            StatusCode::BAD_REQUEST,
            "Select an ordered range up to three minutes.",
        ));
    }
    let vertical = match query.get("role").map(String::as_str) {
        Some("clip") => true,
        Some("a-roll" | "b-roll") => false,
        _ => {
            return Err(problem(
                StatusCode::BAD_REQUEST,
                "Choose a valid clip role.",
            ))
        }
    };
    let permit = slot.try_acquire_owned().map_err(|_| {
        problem(
            StatusCode::TOO_MANY_REQUESTS,
            "An export is already running.",
        )
    })?;
    let directory = tempfile::tempdir().map_err(disk_error)?;
    let input = directory.path().join("source");
    let mut file = File::create(&input).await.map_err(disk_error)?;
    tokio::time::timeout(Duration::from_secs(60), save_upload(body, &mut file))
        .await
        .map_err(|_| problem(StatusCode::REQUEST_TIMEOUT, "The upload took too long."))??;
    drop(file);

    let (directory, permit, output) = tokio::task::spawn_blocking(move || {
        let output = directory.path().join("clip.mp4");
        let invalid = |_| problem(StatusCode::UNPROCESSABLE_ENTITY, "Could not export this footage and range. Check the file format and local FFmpeg tools.");
        let source = ExportSource::open(&input).map_err(invalid)?;
        let (width, height) = source.dimensions();
        if width.max(height) > 3840 || width.min(height) > 2160 {
            return Err(problem(StatusCode::UNPROCESSABLE_ENTITY, "Choose footage no larger than 3840 × 2160."));
        }
        source.export(&output, start, end, vertical).map_err(invalid)?;
        Ok((directory, permit, output))
    })
    .await
    .map_err(|_| problem(StatusCode::INTERNAL_SERVER_ERROR, "The export worker stopped."))??;

    let file = File::open(output).await.map_err(disk_error)?;
    let length = file.metadata().await.map_err(disk_error)?.len();
    let body = stream::try_unfold(
        (file, directory, permit),
        |(mut file, directory, permit)| async move {
            let mut bytes = vec![0; 64 * 1024];
            let read = file.read(&mut bytes).await?;
            if read == 0 {
                return Ok::<_, io::Error>(None);
            }
            bytes.truncate(read);
            Ok(Some((Bytes::from(bytes), (file, directory, permit))))
        },
    );
    Ok((
        [
            (header::CONTENT_TYPE, "video/mp4".to_owned()),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"clip.mp4\"".to_owned(),
            ),
            (header::CONTENT_LENGTH, length.to_string()),
            (header::CACHE_CONTROL, "no-store".to_owned()),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff".to_owned()),
        ],
        Body::from_stream(body),
    )
        .into_response())
}

async fn save_upload(body: Body, file: &mut File) -> WebResult<()> {
    let mut data = body.into_data_stream();
    let mut total = 0;
    let mut magic = Vec::with_capacity(12);
    while let Some(chunk) = data.next().await {
        let chunk =
            chunk.map_err(|_| problem(StatusCode::BAD_REQUEST, "Could not read the upload."))?;
        if chunk.len() > MAX_UPLOAD - total {
            return Err(problem(
                StatusCode::PAYLOAD_TOO_LARGE,
                "Choose a recording no larger than 128 MiB.",
            ));
        }
        if magic.len() < 12 {
            magic.extend_from_slice(&chunk[..chunk.len().min(12 - magic.len())]);
            if magic.len() == 12 && !supported_container(&magic) {
                return Err(problem(
                    StatusCode::UNSUPPORTED_MEDIA_TYPE,
                    "Choose MP4, MOV, MKV, or WebM footage.",
                ));
            }
        }
        file.write_all(&chunk).await.map_err(disk_error)?;
        total += chunk.len();
    }
    if magic.len() < 12 {
        return Err(problem(
            StatusCode::BAD_REQUEST,
            "The recording is missing or incomplete.",
        ));
    }
    file.flush().await.map_err(disk_error)
}

fn supported_container(header: &[u8]) -> bool {
    header.starts_with(b"\x1a\x45\xdf\xa3") || &header[4..8] == b"ftyp"
}
