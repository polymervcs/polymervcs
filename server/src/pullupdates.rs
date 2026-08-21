use std::{collections::HashSet, path::Path, sync::{Arc, Mutex}};

use anyhow::{anyhow, Result};
use bytes::Bytes;
use dioxus::prelude::*;
use prost::Message;
use roaring::RoaringBitmap;
use turso_core::{CheckpointMode, Connection, Database, DatabaseOpts, OpenFlags};
use turso_sync_engine::server_proto::{
    PageData, PageSetRawEncodingProto, PageUpdatesEncodingReq, PullUpdatesApplyMode,
    PullUpdatesProtocol, PullUpdatesReqProtoBody, PullUpdatesRespProtoBody, PullUpdatesStreamKind,
};

const WAL_FRAME_HEADER_SIZE: usize = 24;
const PAGE_SIZE: usize = 4096;

// Serves the read side of Turso's embedded-replica sync protocol
// (https://github.com/tursodatabase/turso/blob/main/cli/sync_server.rs) so
// clients can pull incremental WAL page diffs instead of re-downloading the
// whole db file. Deliberately doesn't implement the protocol's `/v2/pipeline`
// write-replay endpoint: PolymerVCS's writes already go through validated
// REST endpoints (commit/branch/merge/lock), and replaying arbitrary client
// SQL against this db would bypass all of that.
pub(crate) struct PullUpdatesServer {
    // A second, independent connection to the same db file the app's toasty::Db
    // uses. WAL auto-checkpoint is disabled on it so it never rewrites frame
    // numbers a client might be mid-pull against.
    conn: Mutex<Arc<Connection>>,
}

impl PullUpdatesServer {
    pub(crate) fn new(db_path: &Path) -> Result<Self> {
        let path = db_path.to_str().ok_or_else(|| anyhow!("db path is not valid UTF-8: {db_path:?}"))?;
        let (_io, db) = Database::open_new(path, None::<&str>, OpenFlags::default(), DatabaseOpts::new(), None)?;
        let conn = db.connect()?;
        conn.wal_auto_actions_disable();
        Ok(Self { conn: Mutex::new(conn) })
    }

    // Auto-checkpoint is disabled on this connection (see `new`), so nothing
    // else ever reclaims WAL space - call this periodically or the WAL grows
    // forever. Uses Passive specifically: it's the only mode that doesn't
    // take the write lock a log restart needs, so unlike Full/Restart/Truncate
    // it never resets wal_state().max_frame - the counter pull-updates hands
    // out as `server_revision` - out from under a client that pulls again
    // after being offline since the last checkpoint.
    pub(crate) fn checkpoint(&self) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.checkpoint(CheckpointMode::Passive { upper_bound_inclusive: None })?;
        Ok(())
    }

    pub(crate) fn handle_pull_updates(&self, body: &[u8]) -> Result<Vec<u8>> {
        let req = <PullUpdatesReqProtoBody as Message>::decode(body)
            .map_err(|err| anyhow!("Failed to decode PullUpdatesRequest: {err}"))?;

        let encoding = PageUpdatesEncodingReq::try_from(req.encoding).unwrap_or(PageUpdatesEncodingReq::Raw);
        if encoding == PageUpdatesEncodingReq::Zstd {
            return Err(anyhow!("Zstd encoding is not supported"));
        }

        self.handle_page_pull_updates(&req)
    }

    fn handle_page_pull_updates(&self, req: &PullUpdatesReqProtoBody) -> Result<Vec<u8>> {
        let conn = self.conn.lock().unwrap();

        let wal_state = conn.wal_state()?;

        let server_revision: u64 = if req.server_revision.is_empty() {
            wal_state.max_frame
        } else {
            req.server_revision.parse().unwrap_or(wal_state.max_frame)
        };

        let client_revision: u64 = if req.client_revision.is_empty() {
            0
        } else {
            req.client_revision.parse().unwrap_or(0)
        };

        let pages_selector: Option<RoaringBitmap> = if !req.server_pages_selector.is_empty() {
            Some(
                RoaringBitmap::deserialize_from(&req.server_pages_selector[..])
                    .map_err(|err| anyhow!("Failed to parse server_pages_selector: {err}"))?,
            )
        } else {
            None
        };

        let mut seen_pages: HashSet<u32> = HashSet::new();
        let mut pages_to_send: Vec<(u32, Vec<u8>)> = Vec::new();

        let frame_size = WAL_FRAME_HEADER_SIZE + PAGE_SIZE;
        let mut frame_buffer = vec![0u8; frame_size];

        if server_revision > client_revision {
            for frame_no in (client_revision + 1..=server_revision).rev() {
                let frame_info = conn.wal_get_frame(frame_no, &mut frame_buffer)?;

                let page_no = frame_info.page_no;
                // WAL uses 1-based page numbers, sync protocol uses 0-based
                let page_id = page_no - 1;

                if seen_pages.contains(&page_no) {
                    continue;
                }

                if let Some(ref selector) = pages_selector {
                    if !selector.contains(page_id) {
                        continue;
                    }
                }

                seen_pages.insert(page_no);

                let page_data = frame_buffer[WAL_FRAME_HEADER_SIZE..].to_vec();
                pages_to_send.push((page_id, page_data));
            }
        }
        pages_to_send.reverse();

        let db_size = current_db_size_pages(&conn, wal_state.max_frame)?;

        let header = PullUpdatesRespProtoBody {
            server_revision: server_revision.to_string(),
            db_size,
            raw_encoding: Some(PageSetRawEncodingProto {}),
            zstd_encoding: None,
            stream_kind: PullUpdatesStreamKind::Pages as i32,
            apply_mode: PullUpdatesApplyMode::Incremental as i32,
            mvcc_log: None,
            // toasty-driver-turso never opens the db with the experimental MVCC
            // feature, so this connection's mvcc_enabled() is always false -
            // always advertise the plain page-stream protocol.
            protocol: PullUpdatesProtocol::Pages as i32,
        };

        let mut response_body = Vec::new();
        let header_bytes = header.encode_to_vec();
        encode_length_delimited(&mut response_body, &header_bytes);

        for (page_id, page_data) in pages_to_send {
            let page_msg = PageData {
                page_id: page_id as u64,
                encoded_page: Bytes::from(page_data),
            };
            let page_bytes = page_msg.encode_to_vec();
            encode_length_delimited(&mut response_body, &page_bytes);
        }

        Ok(response_body)
    }
}

fn current_db_size_pages(conn: &Connection, max_frame: u64) -> Result<u64> {
    if max_frame > 0 {
        let frame_size = WAL_FRAME_HEADER_SIZE + PAGE_SIZE;
        let mut last_frame = vec![0u8; frame_size];
        let last_info = conn.wal_get_frame(max_frame, &mut last_frame)?;
        Ok(last_info.db_size as u64)
    } else {
        Ok(0)
    }
}

/// Mirrors the reference server's varint length-delimited framing so
/// `turso::sync::Builder` (which speaks that framing) can decode the stream.
fn encode_length_delimited(output: &mut Vec<u8>, data: &[u8]) {
    let mut len = data.len();
    while len >= 0x80 {
        output.push((len as u8) | 0x80);
        len >>= 7;
    }
    output.push(len as u8);
    output.extend_from_slice(data);
}
