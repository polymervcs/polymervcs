use bytes::BytesMut;
use chrono::Utc;
use dokan::CreateFileInfo;
use dokan_sys::win32::*;
use native_db::Database;
use winapi::{shared::ntstatus::*, um::winnt::{self, ACCESS_MASK}};

use crate::{db::{create_working_ancestry, get_committed_from_file_name, get_working_from_file_name, split_path, vc::{committedwinfile::{CommittedWinFile, CommittedWinFileKey}, manytomany::workingancestries::{WorkingAncestries, WorkingAncestriesId}, winfile::{WinFileEntry, WinFileId}, winfilestat::WinFileStat, workingwinfile::{WorkingWinFile, WorkingWinFileEntry, WorkingWinFileKey}}}, dbfs::windows::{requestertoken::RequesterToken, securitydescriptor::SecurityDescriptor}, vcerror::VCError};

enum ReadResult {
    Supercede,
    CreateFileInfo(CreateFileInfo<()>),
}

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
    if let Some((parent, _)) = split_path(&file_name) {
        let r = db.r_transaction()?;

        let parent_security_descriptor = if let Some((working, _)) = get_working_from_file_name(&r, &parent[..])? {
            working.stat.security_descriptor.clone()
        } else if let Some((committed, _)) = get_committed_from_file_name(&r,&parent[..])?  {
            committed.stat.security_descriptor.clone()
        } else {
            return Err(VCError::VFSError(STATUS_ACCESS_DENIED));
        };

        if let Some((existing_child, _)) = get_working_from_file_name(&r, &full[..])? {
            match read_existing_child(desired_access, file_attributes, create_disposition, create_options, delete_on_close, &existing_child.entry.0, existing_child.stat.attributes)? {
                ReadResult::Supercede => {
                    let now = Utc::now();                    
                    let mut new_child = existing_child.clone();
                    new_child.stat.last_access_time = now;
                    new_child.entry = WorkingWinFileEntry(WinFileEntry::File(BytesMut::new()));

                    let rw = db.rw_transaction()?;
                    create_working_ancestry(&rw, &full[..], existing_child.stat.attributes, &existing_child.stat.security_descriptor, now)?;
                    rw.update(existing_child, new_child)?;
                    rw.commit()?;
                },
                ReadResult::CreateFileInfo(cfi) => return Ok(cfi),
            }
        } 
        
        if let Some((existing_child, _)) = get_committed_from_file_name(&r, &full[..])? {
            return match read_existing_child(desired_access, file_attributes, create_disposition, create_options, delete_on_close, &existing_child.entry, existing_child.stat.attributes)? {
                ReadResult::Supercede => {
                    create_new(
                        db,
                        &full,
                        file_attributes,
                        delete_on_close,
                        SecurityDescriptor::new_from_str(&parent_security_descriptor[..])?,
                        security_descriptor,
                        requester_token,
                        false,
                    )
                },
                ReadResult::CreateFileInfo(cfi) => Ok(cfi),
            }
        }

        if create_options & FILE_DIRECTORY_FILE > 0 {
            match create_disposition {
                FILE_CREATE | FILE_OPEN_IF => create_new(
                    db,
                    &full,
                    file_attributes,
                    delete_on_close,
                    SecurityDescriptor::new_from_str(&parent_security_descriptor[..])?,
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
            create_new(
                db,
                &full,
                file_attributes,
                delete_on_close,
                SecurityDescriptor::new_from_str(&parent_security_descriptor[..])?,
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

fn create_new(
    db: &Database,
    file_name: &str,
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

    let rw = db.rw_transaction()?;
    let win_file_id = WinFileId::new(creation_time);
    let parent_win_file_id = create_working_ancestry(&rw, file_name, attributes, &security_descriptor[..], creation_time)?;
    rw.insert(WorkingWinFile{
        win_file_id,
        stat: WinFileStat {
            attributes,
            creation_time,
            last_access_time: creation_time,
            last_write_time: creation_time,
            security_descriptor: security_descriptor.clone(),
        },
        entry: match is_dir {
            true => WorkingWinFileEntry(WinFileEntry::Directory),
            false => WorkingWinFileEntry(WinFileEntry::File(BytesMut::new())),
        }
    })?;
    rw.insert(WorkingAncestries {
        working_ancestries_id: WorkingAncestriesId::new(creation_time),
        parent_win_file_id,
        full_path: file_name.to_owned(),
        win_file_id,
    })?;    
    rw.commit()?;

    Ok(CreateFileInfo{
        context: (),
        is_dir,
        new_file_created: true,
    })
}

fn read_existing_child<T>(
    desired_access: ACCESS_MASK,
    file_attributes: u32,
    create_disposition: u32,
    create_options: u32,
    delete_on_close: bool,
    entry: &WinFileEntry<T>,
    attrs: u32,
) -> Result<ReadResult, VCError>{
    let is_readonly = attrs & winnt::FILE_ATTRIBUTE_READONLY > 0;
    let is_hidden_system =
        attrs & winnt::FILE_ATTRIBUTE_HIDDEN > 0 
        && attrs & winnt::FILE_ATTRIBUTE_SYSTEM > 0
        && !(
            file_attributes & winnt::FILE_ATTRIBUTE_HIDDEN > 0
            && file_attributes & winnt::FILE_ATTRIBUTE_SYSTEM > 0
        );
    if is_readonly && (desired_access & winnt::FILE_WRITE_DATA > 0 || desired_access & winnt::FILE_APPEND_DATA > 0) {
        return Err(VCError::VFSError(STATUS_ACCESS_DENIED));
    }
    if is_readonly && delete_on_close {
        return Err(VCError::VFSError(STATUS_CANNOT_DELETE));
    }
    
    return match entry {
        WinFileEntry::File(_) => {
            if create_options & FILE_DIRECTORY_FILE > 0 {
                return Err(VCError::VFSError(STATUS_NOT_A_DIRECTORY));
            }
            match create_disposition {
                FILE_SUPERSEDE | FILE_OVERWRITE | FILE_OVERWRITE_IF => {
                    if create_disposition != FILE_SUPERSEDE && is_readonly || is_hidden_system {
                        return Err(VCError::VFSError(STATUS_ACCESS_DENIED));
                    }

                    return Ok(ReadResult::Supercede);
                }
                FILE_CREATE => return Err(VCError::VFSError(STATUS_OBJECT_NAME_COLLISION)),
                _ => (),
            }
            Ok(ReadResult::CreateFileInfo(CreateFileInfo {
                context: (),
                is_dir: false,
                new_file_created: false,
            }))
        },
        WinFileEntry::Directory => {
            if create_options & FILE_NON_DIRECTORY_FILE > 0 {
                return Err(VCError::VFSError(STATUS_FILE_IS_A_DIRECTORY))
            }
            return match create_disposition {
                FILE_OPEN | FILE_OPEN_IF => Ok(ReadResult::CreateFileInfo(CreateFileInfo {
                    context: (),
                    is_dir: true,
                    new_file_created: false,
                })),
                FILE_CREATE => Err(VCError::VFSError(STATUS_OBJECT_NAME_COLLISION)),
                _ => Err(VCError::VFSError(STATUS_INVALID_PARAMETER)),
            };
        }
    };
}
