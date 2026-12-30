//! Compiled public UI assets, never files from an account or a host directory.
use axum::{Router, http::header, routing::get};

macro_rules! assets {
    ($router:expr, $mime:literal, $($name:literal),+ $(,)?) => {{
        $router$(.route(concat!("/", $name), get(|| async {
            ([(header::CONTENT_TYPE, $mime)], include_str!(concat!("../../../ui/", $name)))
        })))+
    }};
}

pub(super) fn routes() -> Router {
    let router = assets!(
        Router::new(),
        "text/javascript; charset=utf-8",
        "app.js",
        "accounts.js",
        "classroom.js",
        "exams.js",
        "groups.js",
        "map.js",
        "cloud.js",
        "enrollment.js",
        "course-square.js",
        "planner.js",
        "notes.js",
        "study.js",
        "messages.js",
        "work.js",
        "offline.js",
        "inbox.js",
        "scan.js",
        "delivery.js",
        "batch-planner.js",
        "library.js",
        "liveclass.js",
        "notices.js",
        "insights.js",
        "forum.js",
        "review.js",
        "profile.js",
        "share.js",
        "search.js",
        "snapshot.js",
        "appearance.js",
        "community.js",
        "alerts.js",
    );
    let router = assets!(
        router,
        "text/css; charset=utf-8",
        "ui.css",
        "accounts.css",
        "classroom.css",
        "cloud.css",
        "enrollment.css",
        "planner.css",
        "notes.css",
        "messages.css",
        "work.css",
        "offline.css",
        "inbox.css",
        "scan.css",
        "delivery.css",
        "batch-planner.css",
        "library.css",
        "liveclass.css",
        "insights.css",
        "forum.css",
        "review.css",
        "profile.css",
        "share.css",
        "search.css",
        "snapshot.css",
        "appearance.css",
        "community.css",
    );
    router.route(
        "/icon.png",
        get(|| async {
            (
                [(header::CONTENT_TYPE, "image/png")],
                include_bytes!(concat!(env!("OUT_DIR"), "/icon.png")).as_slice(),
            )
        }),
    )
}
