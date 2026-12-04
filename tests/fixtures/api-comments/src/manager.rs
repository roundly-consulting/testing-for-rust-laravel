use crate::actions::archive_post::ArchivePost;
use crate::actions::{
    publish_post::PublishPost,
};

// TODO: expose PublishPost once it is safe
/* ArchivePost is pending, /* nested */ PublishPost too */

/// Wraps `ArchivePost` later.
pub struct PostsManager;

impl PostsManager {
    #[doc = "PublishPost"]
    pub fn create(&self) -> &'static str {
        let _ = r#"ArchivePost "PublishPost""#;
        let _ = 'P';
        CreatePost.execute();
        "PublishPost"
    }
}
