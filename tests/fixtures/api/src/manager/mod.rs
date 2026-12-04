use crate::actions::{CreateComment, DeleteComment};

pub struct CommentsManager;

impl CommentsManager {
    pub async fn create(&self, input: Input) -> Result<Comment, Error> {
        CreateComment::new().execute(input).await
    }

    pub async fn delete(&self, comment: Comment) -> Result<(), Error> {
        DeleteComment::new().execute(comment).await
    }
}
