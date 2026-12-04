use crate::actions::{CreateComment, DeleteComment, PinComment, UpdateComment};

pub struct CommentsManager;

impl CommentsManager {
    pub fn create(&self) {
        CreateComment.execute();
    }

    pub fn update(&self) {
        UpdateComment.execute();
    }

    pub fn delete(&self) {
        DeleteComment.execute();
    }

    pub fn pin(&self) {
        PinComment.execute();
    }
}
