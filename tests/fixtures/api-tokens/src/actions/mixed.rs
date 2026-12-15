/* pub struct Commented; */

#[derive(Debug)] pub struct OneLine;

pub(crate) struct Internal;

pub struct Real {
    pub inner: u8,
}

#[cfg(test)]
pub struct TestOnly;

#[cfg(test)]
mod tests {
    pub struct FakeMailer;
}

mod nested {
    pub struct Nested;
}
