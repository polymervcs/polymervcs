use crate::appmessage::AppMessage;
use std::convert::Infallible;
use std::sync::Arc;
use atomic_take::AtomicTake;
use tokio::sync::broadcast::{Sender};
use tokio::sync::oneshot;
use warp::Filter;
use warp::http::StatusCode;
use warp::hyper::body::Bytes;

pub async fn init(tx: Sender<AppMessage>) {
    let mut rx = tx.subscribe();
    
    let (_, server) = warp::serve(api(tx.clone()))
        .bind_with_graceful_shutdown(([127, 0, 0, 1], 3030), async move {
            loop {
                if let AppMessage::Quit = rx.recv().await.unwrap() { break; }
            }            
        });
    tokio::task::spawn(server);

    let mut rx = tx.subscribe();
    loop {
        let msg = rx.recv().await.unwrap();
        match msg {
            AppMessage::Quit => break,
            _ => todo!(),
        }
    }
}

fn api(tx: Sender<AppMessage>) -> impl Filter<Extract = (impl warp::Reply,), Error = warp::Rejection> + Clone {
    server_upload(tx)
}

// POST /upload/:path with binary body
fn server_upload(tx: Sender<AppMessage>) -> impl Filter<Extract = (impl warp::Reply,), Error = warp::Rejection> + Clone {
    warp::path!("upload" / String)
            .and(warp::post())
            .and(binary_body())
            .and(with_channel(tx))
            .and_then(handle_upload)
}

fn binary_body() -> impl Filter<Extract = (Bytes,), Error = warp::Rejection> + Clone{
    warp::body::content_length_limit(1024*16).and(warp::body::bytes())
}

fn with_channel(tx: Sender<AppMessage>) -> impl Filter<Extract = (Sender<AppMessage>,), Error = std::convert::Infallible> + Clone {
    warp::any().map(move || tx.clone())
}

async fn handle_upload(path: String, bytes: Bytes, tx: Sender<AppMessage>) -> Result<impl warp::Reply, Infallible>{

    //let (response_tx, response_rx) = oneshot::channel();
    
    // tx.send(AppMessage::CommitAddFile {
    //     responder: Arc::new(AtomicTake::new(response_tx)),
    //     path,
    //     bytes
    // }).unwrap();

    // return match response_rx.await {
    //     Ok(_) => Ok(StatusCode::OK),
    //     Err(_) => Ok(StatusCode::OK),
    // }    

    Ok(StatusCode::OK)
}