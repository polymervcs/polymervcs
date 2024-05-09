pub mod database;

pub mod windows;
pub mod vc;

fn split_path<'a>(file_name: &'a String) -> Option<(&str, &str)> {
    
    let index = match file_name.rfind('\\') {
        Some(index) => index,
        None => return None,
    };

    Some(file_name.split_at(index + 1))
}
