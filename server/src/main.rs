mod op;

use op::register::server_register;
use warp::Filter;

#[tokio::main]
async fn main() {
    warp::serve(server()).run(([127, 0, 0, 1], 3030)).await;
}

pub fn server() -> impl Filter<Extract = (impl warp::Reply,), Error = warp::Rejection> + Clone {
    server_register()
        .or(server_login(db))
}
