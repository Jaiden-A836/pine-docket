//! What the window of Pine Docket can ask for: the page and the list.

use std::path::PathBuf;

use crate::gui::{json_escape, Request, Response};
use crate::{
    describe, query, Store, StoreError, DATA_FILE, DEFAULT_PRIORITY, DEFAULT_TAG, MAX_PRIORITY,
    NOUN, PRIORITY_LABEL, QUERY_HELP, TAG_MAX, TITLE_MAX,
};

const PAGE: &str = include_str!("../assets/index.html");

/// The list file the window works on.
#[derive(Debug)]
pub struct App {
    path: PathBuf,
}

impl App {
    /// Work on the list stored at `path`.
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    /// Answer one request from the page.
    pub fn handle(&mut self, request: &Request) -> Response {
        match (request.method.as_str(), request.path.as_str()) {
            ("GET", "/") => Response::html(PAGE),
            ("GET", "/api/items") => {
                self.respond(|store| Ok(items_json(store, &request.param("q").unwrap_or_default())))
            }
            ("POST", "/api/add") => self.respond(|store| {
                let title = request.param("title").unwrap_or_default();
                let tag = request.param("tag").filter(|tag| !tag.trim().is_empty());
                let priority =
                    match request
                        .param("priority")
                        .filter(|value| !value.trim().is_empty())
                    {
                        Some(value) => Some(value.trim().parse().map_err(|_| {
                            StoreError::Invalid(format!("'{value}' is not a number"))
                        })?),
                        None => None,
                    };
                store.add(&title, tag.as_deref(), priority)?;
                store.save()?;
                Ok(items_json(store, ""))
            }),
            ("POST", "/api/remove") => self.respond(|store| {
                let id: u32 = request
                    .param("id")
                    .and_then(|text| text.parse().ok())
                    .ok_or_else(|| StoreError::Invalid("missing entry number".into()))?;
                if !store.remove(id) {
                    return Err(StoreError::Invalid(format!("no {NOUN} with number {id}")));
                }
                store.save()?;
                Ok(items_json(store, ""))
            }),
            _ => Response::text(404, "not found"),
        }
    }

    fn respond(&self, action: impl FnOnce(&mut Store) -> Result<String, StoreError>) -> Response {
        let result = Store::open(&self.path).and_then(|mut store| action(&mut store));
        match result {
            Ok(json) => Response::json(json),
            Err(err @ StoreError::Invalid(_)) => Response::error(400, &err.to_string()),
            Err(err) => Response::error(500, &err.to_string()),
        }
    }
}

fn items_json(store: &Store, filter: &str) -> String {
    let hits: Vec<&crate::Item> = if filter.trim().is_empty() {
        store.items().iter().collect()
    } else {
        query(store.items(), filter.trim())
    };
    let rows: Vec<String> = hits
        .iter()
        .map(|item| {
            format!(
                "{{\"id\":{},\"title\":\"{}\",\"tag\":\"{}\",\"priority\":{},\"line\":\"{}\"}}",
                item.id,
                json_escape(&item.title),
                json_escape(&item.tag),
                item.priority,
                json_escape(&describe(item))
            )
        })
        .collect();
    format!(
        "{{\"noun\":\"{}\",\"priority_label\":\"{}\",\"query_help\":\"{}\",\"title_max\":{TITLE_MAX},\"tag_max\":{TAG_MAX},\"max_priority\":{MAX_PRIORITY},\"default_priority\":{DEFAULT_PRIORITY},\"default_tag\":\"{}\",\"file\":\"{}\",\"total\":{},\"items\":[{}]}}",
        json_escape(NOUN),
        json_escape(PRIORITY_LABEL),
        json_escape(QUERY_HELP),
        json_escape(DEFAULT_TAG),
        json_escape(DATA_FILE),
        store.items().len(),
        rows.join(",")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str) -> (App, PathBuf) {
        let dir =
            std::env::temp_dir().join(format!("pine-docket-app-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let path = dir.join(DATA_FILE);
        (App::new(path), dir)
    }

    fn post(path: &str, body: &str) -> Request {
        Request {
            method: "POST".into(),
            path: path.into(),
            body: body.into(),
            ..Request::default()
        }
    }

    fn get(path: &str, query: &str) -> Request {
        Request {
            method: "GET".into(),
            path: path.into(),
            query: query.into(),
            ..Request::default()
        }
    }

    fn text(response: &Response) -> String {
        String::from_utf8_lossy(&response.body).into_owned()
    }

    #[test]
    fn serves_the_page() {
        let (mut app, _) = app("page");
        let page = app.handle(&get("/", ""));
        assert_eq!(page.status, 200);
        assert!(text(&page).contains("<form"));
    }

    #[test]
    fn add_list_and_remove_through_the_window() {
        let (mut app, dir) = app("flow");
        assert!(text(&app.handle(&get("/api/items", ""))).contains("\"total\":0"));
        let added = app.handle(&post(
            "/api/add",
            "title=write+the+report&tag=home&priority=2",
        ));
        assert_eq!(added.status, 200, "{}", text(&added));
        assert!(text(&added).contains("write the report"));
        let removed = app.handle(&post("/api/remove", "id=1"));
        assert_eq!(removed.status, 200);
        assert!(text(&removed).contains("\"total\":0"));
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn bad_input_gets_a_readable_error() {
        let (mut app, dir) = app("errors");
        let empty = app.handle(&post("/api/add", "title="));
        assert_eq!(empty.status, 400);
        assert!(text(&empty).contains("error"));
        assert_eq!(
            app.handle(&post("/api/add", "title=x&priority=lots"))
                .status,
            400
        );
        assert_eq!(app.handle(&post("/api/remove", "id=99")).status, 400);
        assert_eq!(app.handle(&post("/api/remove", "")).status, 400);
        assert_eq!(app.handle(&get("/missing", "")).status, 404);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn titles_with_quotes_stay_valid_json() {
        let (mut app, dir) = app("quotes");
        let added = app.handle(&post("/api/add", "title=say+%22hi%22+now"));
        assert!(
            text(&added).contains("say \\\"hi\\\" now"),
            "{}",
            text(&added)
        );
        std::fs::remove_dir_all(dir).ok();
    }
}
