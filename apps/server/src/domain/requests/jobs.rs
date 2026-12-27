//! The background jobs of the Requests domain, one kind per file. `crate::jobs` runs them.

mod refresh_content_requests;
mod submit_content_request;

pub use self::{
    refresh_content_requests::RefreshContentRequests, submit_content_request::SubmitContentRequest,
};
