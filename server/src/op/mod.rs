use argon2::{password_hash::{rand_core::OsRng, PasswordHasher, SaltString}, Argon2 };

pub mod login;
pub mod register;

pub mod session;

pub fn hash(password: &[u8]) -> String {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default().hash_password(password, &salt).unwrap().to_string()
}