use std::{cmp::min, time::SystemTime};

use crate::{
    appmessage::AppMessage, dbfs::windows::{fileattributes::FileAttributes, requestertoken::RequesterToken, securitydescriptor::SecurityDescriptor}, vcerror::VCError
};

use bytes::{Bytes, BytesMut};
use dokan::{CreateFileInfo, FileInfo, FindData, FindStreamData};
use dokan_sys::win32::*;
use native_db::{transaction::RwTransaction, *};
use tokio::sync::broadcast::Sender;
use uuid::Uuid;
use widestring::U16CString;
use winapi::{shared::ntstatus::*, um::winnt::{self, ACCESS_MASK}};

use super::{
    blob::Blob, blobsize::BlobSize, winfile::{WinFile, WinFileDirectory, WinFileEntry}, winfilestat::WinFileStat, working::*
};

fn create_file(
    db: &Database, 
    file_name: String, 
    security_descriptor: SecurityDescriptor, 
    desired_access: ACCESS_MASK,
    file_attributes: u32,
    share_access: u32,
    create_disposition: u32,
    create_options: u32,
    requester_token: RequesterToken
) -> Result<dokan::CreateFileInfo<()>, VCError> {
    if create_disposition > FILE_MAXIMUM_DISPOSITION {
        return Err(VCError::VFSError(STATUS_INVALID_PARAMETER));
    }
    let delete_on_close = create_options & FILE_DELETE_ON_CLOSE > 0;
    
    let full = file_name.clone();
    if let Some((parent, name)) = split_path(&file_name) {
        let r = db.r_transaction()?;

        let parent_win_file = match r.get().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_full, parent)? {
            Some(parent_win_file) => parent_win_file.0,
            None => return Err(VCError::VFSError(STATUS_ACCESS_DENIED)),
        };

        let existing_child =  r.get().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_full, full)?;
        let existing_child_win_file = match &existing_child {
            Some(existing_child) => r.get().primary::<WorkingWinFile>(existing_child.0.win_file_id.as_u128())?,
            None => None,
        };

        if let (Some(existing_child), Some(existing_child_win_file)) = (existing_child, existing_child_win_file) {
            let attrs = existing_child.0.stat.attributes;
            let is_readonly = attrs.value & winnt::FILE_ATTRIBUTE_READONLY > 0;
            let is_hidden_system =
                attrs.value & winnt::FILE_ATTRIBUTE_HIDDEN > 0 
                && attrs.value & winnt::FILE_ATTRIBUTE_SYSTEM > 0
                && !(
                    file_attributes & winnt::FILE_ATTRIBUTE_HIDDEN > 0
                    && file_attributes & winnt::FILE_ATTRIBUTE_SYSTEM > 0
                );
            if is_readonly && (desired_access & winnt::FILE_WRITE_DATA > 0 || desired_access & winnt::FILE_APPEND_DATA > 0)
            {
                return Err(VCError::VFSError(STATUS_ACCESS_DENIED));
            }
            if is_readonly && delete_on_close {
                return Err(VCError::VFSError(STATUS_CANNOT_DELETE));
            }
            
            // do not support alt ntfs streams (for now?)
            
            return match existing_child.0.entry {
                WinFileEntry::File(_) => {
                    if create_options & FILE_DIRECTORY_FILE > 0 {
                        return Err(VCError::VFSError(STATUS_NOT_A_DIRECTORY));
                    }
                    match create_disposition {
                        FILE_SUPERSEDE | FILE_OVERWRITE | FILE_OVERWRITE_IF => {
                            if create_disposition != FILE_SUPERSEDE && is_readonly || is_hidden_system {
                                return Err(VCError::VFSError(STATUS_ACCESS_DENIED));
                            }

                            // reset an already created file
                            let mut new_child = existing_child.clone();
                            new_child.0.stat.last_access_time = SystemTime::now();
                            new_child.0.entry = WinFileEntry::File(BytesMut::new());

                            let rw = db.rw_transaction()?;
                            rw.update(existing_child, new_child)?;
                            rw.commit()?;
                        }
                        FILE_CREATE => return Err(VCError::VFSError(STATUS_OBJECT_NAME_COLLISION)),
                        _ => (),
                    }
                    Ok(CreateFileInfo {
                        context: (),
                        is_dir: false,
                        new_file_created: false,
                    })
                },
                WinFileEntry::Directory(_) => {
                    if create_options & FILE_NON_DIRECTORY_FILE > 0 {
                        return Err(VCError::VFSError(STATUS_FILE_IS_A_DIRECTORY))
                    }
                    return match create_disposition {
                        FILE_OPEN | FILE_OPEN_IF => Ok(CreateFileInfo {
                            context: (),
                            is_dir: true,
                            new_file_created: false,
                        }),
                        FILE_CREATE => Err(VCError::VFSError(STATUS_OBJECT_NAME_COLLISION)),
                        _ => Err(VCError::VFSError(STATUS_INVALID_PARAMETER)),
                    };
                }
            };
        } else if create_options & FILE_DIRECTORY_FILE > 0 {
            match create_disposition {
                FILE_CREATE | FILE_OPEN_IF => create_file_create_new(
                    db,
                    name,
                    parent,
                    file_attributes,
                    delete_on_close,
                    SecurityDescriptor::new_from_str(parent_win_file.stat.security_descriptor)?,
                    security_descriptor,
                    requester_token,
                    true,
                ),
                FILE_OPEN => Err(VCError::VFSError(STATUS_OBJECT_NAME_NOT_FOUND)),
                _ => Err(VCError::VFSError(STATUS_INVALID_PARAMETER)),
            }
        } else if create_disposition == FILE_OPEN || create_disposition == FILE_OVERWRITE {
            Err(VCError::VFSError(STATUS_OBJECT_NAME_NOT_FOUND))
        } else {
            create_file_create_new(
                db,
                name,
                parent,
                file_attributes,
                delete_on_close,
                SecurityDescriptor::new_from_str(parent_win_file.stat.security_descriptor)?,
                security_descriptor,
                requester_token,
                false,
            )
        }   
    } else {
        if create_disposition == FILE_OPEN || create_disposition == FILE_OPEN_IF {
            if create_options & FILE_NON_DIRECTORY_FILE > 0 {
                Err(VCError::VFSError(STATUS_FILE_IS_A_DIRECTORY))
            } else {
                // "create" the root dir
                Ok(CreateFileInfo {
                    context: (),
                    is_dir: true,
                    new_file_created: false,
                })
            }
        } else {
            Err(VCError::VFSError(STATUS_INVALID_PARAMETER))
        }
    }
}

fn create_file_create_new(
    db: &Database,
    name: &str,
    hierarchy: &str,
    attributes: u32,
    delete_on_close: bool,
    parent_security_descriptor: SecurityDescriptor,
    creator_security_descriptor: SecurityDescriptor,
    token: RequesterToken,
    is_dir: bool
) -> Result<dokan::CreateFileInfo<()>, VCError> {
    if attributes & winnt::FILE_ATTRIBUTE_READONLY > 0 && delete_on_close {
        return Err(VCError::VFSError(STATUS_CANNOT_DELETE));
    }

    let security_descriptor = SecurityDescriptor::new_inherited(
        parent_security_descriptor,
        creator_security_descriptor,
        token,
        is_dir
    )?.to_str();

    let win_file_id = Uuid::now_v7();
    let now = SystemTime::now();

    let rw = db.rw_transaction()?;

    rw.insert(WorkingWinFile(WinFile {
        win_file_id,
        name: name.to_string(),
        hierarchy: hierarchy.to_string(),
        stat: WinFileStat {
            attributes: FileAttributes::new(attributes),
            creation_time: now,
            last_access_time: now,
            last_write_time: now,
            security_descriptor,
            pending_delete: delete_on_close,
        },
        entry: match is_dir {
            true => WinFileEntry::Directory(WinFileDirectory{}),
            false => WinFileEntry::File(BytesMut::new()),
        },
    }))?;
    rw.commit()?;

    Ok(CreateFileInfo{
        context: (),
        is_dir,
        new_file_created: true,
    })
}

fn cleanup(db: &Database, file_name: String, delete: bool) -> Result<(), VCError> {
    if !delete {
        return Ok(())
    }
    
    let r = db.r_transaction()?;
    if let Some(win_file) = r.get().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_full, file_name)? {
        let rw = db.rw_transaction()?;
        rw.remove(win_file)?;
        rw.commit()?;
    }

    Ok(())
}

fn read_file(db: &Database, file_name: String, buffer_length: usize, offset: usize) -> Result<Bytes, VCError> {
    let r = db.r_transaction()?;

    if let Some(win_file) = r.get().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_full, &file_name[..])? {
        let bytes = match win_file.0.entry {
            super::winfile::WinFileEntry::File(bytes) => bytes.freeze(),
            super::winfile::WinFileEntry::Directory(_) => return Err(VCError::VFSError(STATUS_INVALID_DEVICE_REQUEST)),
        };        

        let len = min(bytes.len(), buffer_length - offset);

        let bytes = bytes.slice(offset..offset + len);
        return Ok(bytes);

    // } else if let Some(win_file) = r.get().secondary::<CommitedWinFile>(CommitedWinFileKey::get_secondary_key_full, &file_name[..])? {
    //     let blob_hashes = match win_file.0.entry {
    //         super::winfile::WinFileEntry::File(blob_hashes) => blob_hashes,
    //         super::winfile::WinFileEntry::Directory(_) => return Err(VCError::VFSError(STATUS_INVALID_DEVICE_REQUEST)),
    //     };   
        
    //     let mut running_offset = offset;
    //     for blob_hash in &blob_hashes {
    //         let bytes = match r.get().primary::<Blob>(Blob { blob_hash: *blob_hash, bytes: Bytes::new(), }.native_db_primary_key())? {
    //             Some(blob) => blob.bytes,
    //             None => return Ok(Bytes::new()),
    //         };

    //         if running_offset > bytes.len() {
    //             running_offset -= bytes.len();
    //             continue;
    //         }

    //         let read_length = min(buffer_length, bytes.len() - running_offset);
    //         let bytes = bytes.slice(running_offset..running_offset + read_length);
    //         return Ok(bytes);        
    //     }

    //     return Err(VCError::VFSError(STATUS_INVALID_DEVICE_REQUEST));
    } 
    
    return Err(VCError::VFSError(STATUS_INVALID_DEVICE_REQUEST));
}

fn write_file(db: &Database, file_name: String, buffer: Bytes, offset: usize) -> Result<usize, VCError> {
    let r = db.r_transaction()?;
    // working file already exists
    if let Some(mut win_file) = r.get().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_full, &file_name[..])? {
        let win_file_old = win_file.clone();

        let entry = win_file.0.entry.clone();
        let mut bytes = match entry {
            WinFileEntry::File(bytes) => bytes,
            WinFileEntry::Directory(_) => return Err(VCError::VFSError(STATUS_INVALID_DEVICE_REQUEST)),
        };        

        if offset + buffer.len() > bytes.len() {
            bytes.resize(offset + buffer.len(), 0)
        }

        bytes[offset..offset+buffer.len()].copy_from_slice(&buffer);

        win_file.0.entry = WinFileEntry::File(bytes);
        win_file.0.stat.last_write_time = SystemTime::now();

        let rw = db.rw_transaction()?;
        rw.update(win_file_old, win_file)?;
        rw.commit()?;

        return Ok(buffer.len());
    }

    // neither commited nor working file exists
    return Err(VCError::VFSError(STATUS_ACCESS_DENIED));
}

fn set_end_of_file(db: &Database, file_name: String, offset: i64) -> Result<(), VCError> {
    let r = db.r_transaction()?;
    let mut win_file = if let Some(win_file) = r.get().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_full, file_name)? {
        win_file
    } else {
        return Err(VCError::VFSError(STATUS_ACCESS_DENIED));
    };
    let win_file_old = win_file.clone();

    let mut bytes = match win_file.0.entry.clone() {
        WinFileEntry::File(bytes) => bytes,
        WinFileEntry::Directory(_) => return Err(VCError::VFSError(STATUS_INVALID_DEVICE_REQUEST)),
    };

    let new_len = (bytes.len() as i64) + offset;
    bytes.resize(new_len as usize, 0u8);
    
    win_file.0.entry = WinFileEntry::File(bytes);
    win_file.0.stat.last_access_time = SystemTime::now();
    win_file.0.stat.last_write_time = SystemTime::now();

    let rw = db.rw_transaction()?;
    rw.update(win_file_old, win_file)?;
    rw.commit()?;   

    Ok(())   
}

fn set_allocation_size(db: &Database, file_name: String, size: i64) -> Result<(), VCError> {
    let r = db.r_transaction()?;
    let mut win_file = if let Some(win_file) = r.get().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_full, file_name)? {
        win_file
    } else {
        return Err(VCError::VFSError(STATUS_ACCESS_DENIED));
    };

    let win_fine_old = win_file.clone();

    let mut bytes = match win_file.0.entry {
        WinFileEntry::File(bytes) => bytes,
        WinFileEntry::Directory(_) => return Err(VCError::VFSError(STATUS_INVALID_DEVICE_REQUEST)),
    };

    bytes.resize(size as usize, 0u8);

    win_file.0.entry = WinFileEntry::File(bytes);
    win_file.0.stat.last_access_time = SystemTime::now();
    win_file.0.stat.last_write_time = SystemTime::now();

    let rw = db.rw_transaction()?;
    rw.update(win_fine_old, win_file)?;
    rw.commit()?;   

    Ok(())
}

fn delete_file(db: &Database, file_name: String) -> Result<bool, VCError> {
    let r = db.r_transaction()?;

    if let Some(win_file) = r.get().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_full, file_name)? {
        let mut win_file_new = win_file.clone();
        win_file_new.0.stat.pending_delete = true;

        let rw = db.rw_transaction()?;
        rw.update(win_file, win_file_new)?;
        rw.commit()?;
        
        Ok(true)
    } else {
        Ok(false)
    }
}

fn delete_directory(db: &Database, file_name: String) -> Result<(), VCError> {
    let r = db.r_transaction()?;
    if let Some(win_file) = r.get().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_full, file_name)? {
        if let WinFileEntry::File(_) = &win_file.0.entry {
            return Err(VCError::VFSError(STATUS_DIRECTORY_NOT_EMPTY));
        }
        
        if &win_file.0.name == "" {
            // Root directory can't be deleted.
            return Err(VCError::VFSError(STATUS_ACCESS_DENIED));
        }

        let hierarchy = win_file.0.hierarchy.clone();
        let no_children = r.scan().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_hierarchy)?
            .start_with(&hierarchy[..])
            .filter(|w| w.0.hierarchy.len() != hierarchy.len())
            .peekable()
            .peek()
            .is_none();

        if !no_children {
            return Err(VCError::VFSError(STATUS_DIRECTORY_NOT_EMPTY));
        }

        let rw = db.rw_transaction()?;
        rw.remove(win_file)?;
        rw.commit()?;

        return Ok(());
    } 

    Err(VCError::VFSError(STATUS_INVALID_DEVICE_REQUEST))
}

fn move_file(db: &Database, file_name: String, new_file_name: String, replace_if_existing: bool) -> Result<(), VCError> {
    let full = file_name.clone();
    let (hierarchy, name) = match split_path(&file_name) {
        Some(t) => t,
        None => { return Err(VCError::VFSError(STATUS_OBJECT_NAME_INVALID)) }
    }; 
    
    let r = db.r_transaction()?;

    let win_file = if let Some(win_file) = r.get().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_full, &full[..])? {
        win_file
    } else {
        return Err(VCError::VFSError(STATUS_FILE_INVALID));
    };    

    let full_new = new_file_name.clone();
    let (hierarchy_new, name_new) = match split_path(&new_file_name) {
        Some(t) => t,
        None => { return Err(VCError::VFSError(STATUS_OBJECT_NAME_INVALID)) }
    }; 

    // check if dest exists
    if let Some(existing_win_file) = r.get().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_full, &full_new[..])? {
        if !replace_if_existing {
            return Err(VCError::VFSError(STATUS_OBJECT_NAME_COLLISION));
        }
        
        if &existing_win_file.0.stat.attributes.value & winnt::FILE_ATTRIBUTE_READONLY > 0 {
            return Err(VCError::VFSError(STATUS_ACCESS_DENIED));
        }

        // can't move or rename a file to an already existing directory and vice versa
        match (&win_file.0.entry, &existing_win_file.0.entry) {
            (WinFileEntry::Directory(_), WinFileEntry::File(_)) => return Err(VCError::VFSError(STATUS_OBJECT_NAME_INVALID)),
            (WinFileEntry::Directory(_), WinFileEntry::Directory(_)) => return Err(VCError::VFSError(STATUS_OBJECT_NAME_INVALID)),
            _ => ()
        }
    }    

    // move dir and all children
    let rw = db.rw_transaction()?;
    if let WinFileEntry::Directory(_) = win_file.0.entry {
        let children = r.scan().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_hierarchy)?
            .start_with(&win_file.0.hierarchy[..])
            .filter(|w| w.0.hierarchy == &name[..])
            .collect::<Vec<_>>();
        
        for child in children {
            move_win_file(&rw, child, name_new, hierarchy, hierarchy_new)?
        }
    } 
    move_win_file(&rw, win_file, name_new, hierarchy, hierarchy_new)?;
    rw.commit()?;

    Ok(())
}

fn move_win_file(rw: &RwTransaction, win_file: WorkingWinFile, name_new: &str, hierarchy: &str, hierarchy_new: &str) -> Result<(), VCError> {
    let mut win_file_new = win_file.clone();
    win_file_new.0.hierarchy = win_file_new.0.hierarchy.replacen(hierarchy, hierarchy_new, 1);
    win_file_new.0.name = name_new.to_owned();
    Ok(rw.update(win_file, win_file_new)?)
}

fn close_file(db: &Database, file_name: String) -> Result<(), VCError> {
    let r = db.r_transaction()?;
    if let Some(win_file) = r.get().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_full, file_name)? {
        if &win_file.0.name == "\\" && &win_file.0.hierarchy == "" {
            return Ok(())
        }        
        
        let mut win_file_new = win_file.clone();
        let now = SystemTime::now();
        win_file_new.0.stat.last_access_time = now;
        win_file_new.0.stat.last_write_time = now;

        let rw = db.rw_transaction()?;
        rw.update( win_file, win_file_new)?;     
        rw.commit()?;
    }
    
    Ok(())
}

fn get_file_info(db: &Database, file_name: String) -> Result<FileInfo, VCError> {
    let r = db.r_transaction()?;
    if let Some(win_file) = r.get().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_full, &file_name[..])? {
        
        let (is_directory, file_size) = match win_file.0.entry {
            WinFileEntry::File(bytes) =>(false, bytes.len() as u64),
            WinFileEntry::Directory(_) => (true, 0),
        };
        
        return Ok(FileInfo {
            attributes: win_file.0.stat.attributes.get_output(is_directory),
            creation_time: win_file.0.stat.creation_time,
            last_access_time: win_file.0.stat.last_access_time,
            last_write_time: win_file.0.stat.last_write_time,
            file_size,
            number_of_links: 1,
            file_index: win_file.0.win_file_id.to_u128_le() as u64,
        });
    // } else if let Some(win_file) = r.get().secondary::<CommitedWinFile>(CommitedWinFileKey::get_secondary_key_full, &file_name[..])? {
    //     let win_file = win_file.0;
    //     return Ok(FileInfo {
    //         attributes: win_file.stat.attributes.get_output(false),
    //         creation_time: win_file.stat.creation_time,
    //         last_access_time: win_file.stat.last_access_time,
    //         last_write_time: win_file.stat.last_write_time,
    //         file_size: 1_000u64, //win_file.stat.file_size,
    //         number_of_links: 1,
    //         file_index: 0u64 //win_file.stat.file_metadata_id,
    //     });
    }

    // neither commited nor working file exists
    return Err(VCError::VFSError(STATUS_ACCESS_DENIED));
}

fn set_file_attributes(db: &Database, file_name: String, file_attributes: u32) -> Result<(), VCError> {
    let r = db.r_transaction()?;
    if let Some(win_file) = r.get().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_full, file_name)? {

        let mut win_file_new = win_file.clone();
        win_file_new.0.stat.attributes = FileAttributes::new(file_attributes);

        let rw = db.rw_transaction()?;
        rw.update( win_file, win_file_new)?;
        rw.commit()?;
    }
    
    Ok(())
}

fn set_file_time(db: &Database, file_name: String) -> Result<(), VCError> {
    let r = db.r_transaction()?;
    if let Some(win_file) = r.get().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_full, file_name)? {

        let mut win_file_new = win_file.clone();
        let now = SystemTime::now();
        win_file_new.0.stat.last_access_time = now;

        let rw = db.rw_transaction()?;
        rw.update( win_file, win_file_new)?;
        rw.commit()?;
    }
    
    Ok(())
}

fn find_files(db: &Database, file_name: String) -> Result<Vec<FindData>, VCError> {
    let r = db.r_transaction()?;
    let mut find_data = Vec::new();

    let win_file = if let Some(win_file) = r.get().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_full, &file_name[..])? {
        win_file
    } else {
        return Ok(find_data);
    };

    let children = r.scan().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_hierarchy)?
            .start_with(win_file.0.hierarchy)
            .filter(|w| w.0.hierarchy == file_name)
            .collect::<Vec<_>>();    

    for child in children {
        let (is_directory, file_size) = match child.0.entry {
            WinFileEntry::File(bytes) => (false, bytes.len() as u64),
            WinFileEntry::Directory(_) => (true, 0u64),
        };

        find_data.push(FindData {
            attributes: child.0.stat.attributes.get_output(is_directory),
            creation_time: child.0.stat.creation_time,
            last_access_time: child.0.stat.last_access_time,
            last_write_time: child.0.stat.last_write_time,
            file_size: file_size,
            file_name: U16CString::from_str(child.0.name).unwrap(),
        });
    }
    
    Ok(find_data)
}

fn find_streams(db: &Database, file_name: String) -> Result<Vec<FindStreamData>, VCError> {
    let r = db.r_transaction()?;
    let mut find_stream_data = Vec::new();

    let win_file = if let Some(win_file) = r.get().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_full, file_name)? {
        win_file
    } else {
        return Ok(find_stream_data);
    };

    if let WinFileEntry::File(bytes) = win_file.0.entry {
        find_stream_data.push(FindStreamData {
            size: bytes.len() as i64,
            name: U16CString::from_str("::$DATA").unwrap(),
        });
    };

    Ok(find_stream_data)
}

fn get_file_security(db: &Database, file_name: String) -> Result<SecurityDescriptor, VCError> {
    let r = db.r_transaction()?;
    
    let win_file = if let Some(win_file) = r.get().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_full, file_name)? {
        win_file
    } else {
        return Err(VCError::VFSError(STATUS_FILE_INVALID));
    };

    SecurityDescriptor::new_from_str(win_file.0.stat.security_descriptor)
}

fn set_file_security(db: &Database, file_name: String, _security_information: u32, security_descriptor: SecurityDescriptor,) -> Result<(), VCError> {
    let r = db.r_transaction()?;
    
    let win_file = if let Some(win_file) = r.get().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_full, file_name)? {
        win_file
    } else {
        return Err(VCError::VFSError(STATUS_FILE_INVALID));
    };

    let mut new_win_file = win_file.clone();
    new_win_file.0.stat.last_access_time = SystemTime::now();
    new_win_file.0.stat.security_descriptor = security_descriptor.to_str();

    let rw = db.rw_transaction()?;
    rw.update(win_file, new_win_file)?;
    rw.commit()?;    
    Ok(())
}

pub async fn init(tx: Sender<AppMessage>) -> Result<(), VCError> {
    let mut builder = DatabaseBuilder::new();
    builder.define::<Blob>()?;    
    builder.define::<BlobSize>()?;
    //builder.define::<CommitedWinFile>()?;
    builder.define::<WorkingWinFile>()?;
    
    let db_path = "./vcdb";

    let db = match builder.open(&db_path) {
        Ok(db) => db,
        Err(_) => match builder.create(&db_path) {
            Ok(db) => db,
            Err(err) => return Err(VCError::DatabaseError(err)),
        }
    };   
         
    if let None = db.r_transaction()?.get().primary::<BlobSize>(0u64)? {
        let rw: RwTransaction = db.rw_transaction()?;
        rw.insert(BlobSize { id: 0, min: 128, average: 512, max: 2048 })?;
        rw.commit()?;
    };

    if let None = db.r_transaction()?.get().primary::<WorkingWinFile>(WorkingWinFile::root_win_file_id().as_u128())? {
        let rw = db.rw_transaction()?;
        rw.insert(WorkingWinFile::root())?;
        rw.commit()?;
    }

    let mut rx = tx.subscribe();
    while let Ok(msg) = rx.recv().await {
        match msg {
            AppMessage::Createfile { responder, path, security_descriptor, desired_access, file_attributes, share_access, create_disposition, create_options, requester_token } => {
                let res = create_file(&db, path, security_descriptor, desired_access, file_attributes, share_access, create_disposition, create_options, requester_token);
                responder.take().unwrap().send(res).unwrap();
            },
            AppMessage::Cleanup { responder, path, delete } => {
                let res = cleanup(&db, path, delete);
                responder.take().unwrap().send(res).unwrap();
            },
            AppMessage::ReadFile { responder, path, buffer_length, offset } => {
                let res = read_file(&db, path, buffer_length, offset);
                responder.take().unwrap().send(res).unwrap();
            },
            AppMessage::WriteFile { responder, path, buffer, offset }  => {
                let res = write_file(&db, path, buffer, offset);
                responder.take().unwrap().send(res).unwrap();
            },
            AppMessage::SetEndOfFile { responder, path, offset } => {
                let res = set_end_of_file(&db, path, offset);
                responder.take().unwrap().send(res).unwrap();
            },
            AppMessage::SetAllocationSize { responder, path, size } => {
                let res = set_allocation_size(&db, path, size);
                responder.take().unwrap().send(res).unwrap();
            },
            AppMessage::DeleteFile { responder, path } => {
                let res = delete_file(&db, path);
                responder.take().unwrap().send(res).unwrap();
            },
            AppMessage::DeleteDirectory { responder, path } => {
                let res = delete_directory(&db, path);
                responder.take().unwrap().send(res).unwrap();
            },
            AppMessage::MoveFile { responder, file_name, new_file_name, replace_if_existing } => {
                let res: Result<(), VCError> = move_file(&db, file_name, new_file_name, replace_if_existing);
                responder.take().unwrap().send(res).unwrap();
            },
            AppMessage::CloseFile { responder, path } => { 
                let res = close_file(&db, path);
                responder.take().unwrap().send(res).unwrap();
            },
            AppMessage::GetFileInfo { responder, path } => {
                let res = get_file_info(&db, path);
                responder.take().unwrap().send(res).unwrap();
            },
            AppMessage::SetFileAttributes { responder, path, file_attributes } => {
                let res = set_file_attributes(&db, path, file_attributes);
                responder.take().unwrap().send(res).unwrap();
            },
            AppMessage::SetFileTime { responder, path } => {
                let res = set_file_time(&db, path);
                responder.take().unwrap().send(res).unwrap();
            },
            AppMessage::FindFiles { responder, path } => {
                let res = find_files(&db, path);
                responder.take().unwrap().send(res).unwrap();
            },
            AppMessage::FindStreams { responder, path } => {
                let res = find_streams(&db, path);
                responder.take().unwrap().send(res).unwrap();
            },
            AppMessage::GetFileSecurity { responder, path } => {
                let res = get_file_security(&db, path);
                responder.take().unwrap().send(res).unwrap();
            },
            AppMessage::SetFileSecurity { responder, path, security_information, security_descriptor } => {
                let res = set_file_security(&db, path, security_information, security_descriptor);
                responder.take().unwrap().send(res).unwrap();
            }
            AppMessage::Quit => break,
            _ => continue,
        }
    }

    Ok(())
}

fn split_path<'a>(file_name: &'a String) -> Option<(&str, &str)> {
    
    let index = match file_name.rfind('\\') {
        Some(index) => index,
        None => return None,
    };

    Some(file_name.split_at(index + 1))
}
