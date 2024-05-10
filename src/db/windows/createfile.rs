use std::time::SystemTime;

use bytes::BytesMut;
use chrono::Utc;
use dokan::CreateFileInfo;
use dokan_sys::win32::*;
use native_db::*;
use uuid::Uuid;
use winapi::{shared::ntstatus::*, um::winnt::{self, ACCESS_MASK}};

use crate::{db::{split_path, vc::workingwinfile::{WorkingWinFile, WorkingWinFileKey}}, dbfs::windows::{fileattributes::FileAttributes, requestertoken::RequesterToken, securitydescriptor::SecurityDescriptor}, vcerror::VCError};

use super::{winfile::{WinFile, WinFileDirectory, WinFileEntry, WinFileId}, winfilestat::WinFileStat};

pub fn create_file(
    db: &Database, 
    file_name: String, 
    security_descriptor: SecurityDescriptor, 
    desired_access: ACCESS_MASK,
    file_attributes: u32,
    _share_access: u32,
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
            Some(existing_child) => r.get().primary::<WorkingWinFile>(existing_child.0.win_file_id.0.as_u128())?,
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
                            new_child.0.stat.last_access_time = Utc::now();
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

    let creation_time = Utc::now();
    let win_file_id = WinFileId::new(creation_time);

    let rw = db.rw_transaction()?;

    rw.insert(WorkingWinFile(WinFile {
        win_file_id,
        name: name.to_string(),
        hierarchy: hierarchy.to_string(),
        stat: WinFileStat {
            attributes: FileAttributes::new(attributes),
            creation_time: creation_time,
            last_access_time: creation_time,
            last_write_time: creation_time,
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
