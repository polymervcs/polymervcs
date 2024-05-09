pub mod blob;
pub mod blobsize;
pub mod committed;
pub mod database;
pub mod winfile;
pub mod winfilestat;
pub mod working;

pub mod windows;

fn split_path<'a>(file_name: &'a String) -> Option<(&str, &str)> {
    
    let index = match file_name.rfind('\\') {
        Some(index) => index,
        None => return None,
    };

    Some(file_name.split_at(index + 1))
}
