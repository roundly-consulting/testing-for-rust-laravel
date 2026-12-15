use crate::actions::CreateComment as Create;
use crate::actions::{DeleteComment as Delete, PinComment};

pub struct CommentsManager;

impl CommentsManager {
    pub async fn create(&self, input: Input) -> Result<Comment, Error> {
        Create::new().execute(input).await
    }

    pub async fn delete(&self, comment: Comment) -> Result<(), Error> {
        Delete::new().execute(comment).await
    }
}
