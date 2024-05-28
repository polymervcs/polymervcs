use windres::Build;

fn main() {
    Build::new().compile("vc.rc").unwrap();
}