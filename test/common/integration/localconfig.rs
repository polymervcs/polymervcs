//! The local config file: `LocalConfig::{ensure_exists, read, write, read_or_recover}`, each given a path in its own
//! temporary folder. Where the client finds the file (`LocalConfig::path`) is `TestHome`'s, in `home.rs`; the JSON
//! itself is pinned in `savedjson.rs`.

use std::{
    fs,
    path::{Path, PathBuf},
};

use common::{
    auth::validation::serverurl::ServerUrl,
    localconfig::{
        difftool::DiffTool,
        localconfig::{GuiState, LocalConfig, SignedInState},
        mergetool::MergeTool,
    },
};
#[cfg(unix)]
use rstest::rstest;
use tempfile::TempDir;

/// A temporary folder, and where the config goes in it: `.pvcs/config.json`, as under the home folder. The `.pvcs`
/// folder isn't made.
fn home() -> Result<(TempDir, PathBuf), anyhow::Error> {
    let dir = TempDir::new()?;
    let config_path = dir.path().join(".pvcs").join("config.json");
    Ok((dir, config_path))
}

/// A home with `bytes` already in its config file
fn home_with(bytes: &[u8]) -> Result<(TempDir, PathBuf), anyhow::Error> {
    let (dir, config_path) = home()?;
    fs::create_dir_all(config_path.parent().unwrap())?;
    fs::write(&config_path, bytes)?;
    Ok((dir, config_path))
}

/// Where `read_or_recover` moves a config it can't read
fn backup_path(config_path: &Path) -> PathBuf {
    config_path.with_file_name("config.json.bak")
}

/// A config with settings that aren't the default's
fn some_config() -> Result<LocalConfig, anyhow::Error> {
    Ok(LocalConfig {
        workspaces: vec![PathBuf::from("/home/user/game"), PathBuf::from("/home/user/old game")],
        gui_state: GuiState::SignedIn(SignedInState { server_url: ServerUrl::try_new("pvcs.example.com")?, gui_view: Default::default() }),
        merge_tool: Some(MergeTool::Custom { exec: r#"tool "$WORKSPACE" "$MERGED""#.to_owned() }),
        diff_tool: Some(DiffTool::Meld),
        ..LocalConfig::default()
    })
}

/// The file's permission bits
#[cfg(unix)]
fn mode(path: &Path) -> Result<u32, anyhow::Error> {
    use std::os::unix::fs::PermissionsExt;
    Ok(fs::symlink_metadata(path)?.permissions().mode() & 0o777)
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) -> Result<(), anyhow::Error> {
    use std::os::unix::fs::PermissionsExt;
    Ok(fs::set_permissions(path, fs::Permissions::from_mode(mode))?)
}

// Not JSON a config can be read from
const NOT_A_CONFIG: &[(&str, &[u8])] = &[
    ("empty", b""),
    ("not JSON", b"not json"),
    ("cut short", b"{\n  \"workspaces\": [\n    \"/home/u"),
    // (`[]` isn't here: serde reads a struct from a list too, and an empty one is the default)
    ("null", b"null"),
    ("a string", br#""config""#),
    ("an unknown merge tool", br#"{"merge_tool": "NewTool"}"#),
    ("a workspace that isn't a path", br#"{"workspaces": [1]}"#),
    ("not UTF-8", b"{\"workspaces\": [\"\xff\"]}"),
];

mod ensure_exists {
    use super::*;

    #[test]
    fn writes_the_default_config_and_its_folder() -> Result<(), anyhow::Error> {
        let (_dir, config_path) = home()?;
        LocalConfig::ensure_exists(&config_path)?;
        assert_eq!(fs::read_to_string(&config_path)?, serde_json::to_string_pretty(&LocalConfig::default())?);
        Ok(())
    }

    #[test]
    fn leaves_a_config_that_is_there_alone() -> Result<(), anyhow::Error> {
        let (_dir, config_path) = home()?;
        some_config()?.write(&config_path)?;
        let before = fs::read(&config_path)?;
        LocalConfig::ensure_exists(&config_path)?;
        assert_eq!(fs::read(&config_path)?, before);
        Ok(())
    }

    #[test]
    fn leaves_a_config_it_cannot_read_alone() -> Result<(), anyhow::Error> {
        let (_dir, config_path) = home_with(b"not json")?;
        LocalConfig::ensure_exists(&config_path)?;
        assert_eq!(fs::read(&config_path)?, b"not json");
        Ok(())
    }

    #[test]
    fn a_file_where_its_folder_goes_is_an_error() -> Result<(), anyhow::Error> {
        let (_dir, config_path) = home()?;
        fs::write(config_path.parent().unwrap(), "a file")?;
        assert!(LocalConfig::ensure_exists(&config_path).is_err());
        assert_eq!(fs::read_to_string(config_path.parent().unwrap())?, "a file");
        Ok(())
    }
}

mod read_and_write {
    use super::*;

    #[test]
    fn a_written_config_reads_back() -> Result<(), anyhow::Error> {
        let (_dir, config_path) = home()?;
        let config = some_config()?;
        config.write(&config_path)?;
        assert_eq!(fs::read_to_string(&config_path)?, serde_json::to_string_pretty(&config)?);
        assert_eq!(LocalConfig::read(&config_path)?, config);
        Ok(())
    }

    #[test]
    fn a_missing_config_reads_as_the_default_and_is_written() -> Result<(), anyhow::Error> {
        let (_dir, config_path) = home()?;
        assert_eq!(LocalConfig::read(&config_path)?, LocalConfig::default());
        assert_eq!(fs::read_to_string(&config_path)?, serde_json::to_string_pretty(&LocalConfig::default())?);
        Ok(())
    }

    /// The file is emptied before it's written, so nothing of a longer config is left after a shorter one
    #[test]
    fn a_shorter_config_replaces_a_longer_one() -> Result<(), anyhow::Error> {
        let (_dir, config_path) = home()?;
        some_config()?.write(&config_path)?;
        LocalConfig::default().write(&config_path)?;
        assert_eq!(fs::read_to_string(&config_path)?, serde_json::to_string_pretty(&LocalConfig::default())?);
        assert_eq!(LocalConfig::read(&config_path)?, LocalConfig::default());
        Ok(())
    }

    #[test]
    fn a_config_that_is_not_a_config_is_an_error_naming_the_file() -> Result<(), anyhow::Error> {
        for (name, bytes) in NOT_A_CONFIG {
            let (_dir, config_path) = home_with(bytes)?;
            let err = LocalConfig::read(&config_path).expect_err(name);
            let message = format!("{err:#}");
            assert!(message.contains(&config_path.display().to_string()), "{name}: {message}");
            // Nothing is changed: `read_or_recover` decides what to do with it
            assert_eq!(fs::read(&config_path)?, *bytes, "{name}");
        }
        Ok(())
    }

    #[test]
    fn a_folder_where_the_config_goes_is_an_error() -> Result<(), anyhow::Error> {
        let (_dir, config_path) = home()?;
        fs::create_dir_all(&config_path)?;
        let err = LocalConfig::read(&config_path).unwrap_err();
        assert!(format!("{err:#}").starts_with("Failed to read local config"), "{err:#}");
        assert!(LocalConfig::default().write(&config_path).is_err());
        assert!(config_path.is_dir());
        Ok(())
    }

    #[test]
    fn a_file_where_the_folder_goes_is_an_error() -> Result<(), anyhow::Error> {
        let (_dir, config_path) = home()?;
        fs::write(config_path.parent().unwrap(), "a file")?;
        assert!(LocalConfig::read(&config_path).is_err());
        assert!(some_config()?.write(&config_path).is_err());
        assert_eq!(fs::read_to_string(config_path.parent().unwrap())?, "a file");
        Ok(())
    }
}

/// A write replaces the whole config at once, so nothing (the GUI's watcher, `cmd`, the next start) ever reads one
/// that's half-written, and a write that fails leaves the config as it was
mod replacing {
    use super::*;

    /// The files in the config's folder, sorted
    fn folder(config_path: &Path) -> Result<Vec<String>, anyhow::Error> {
        let mut names = vec![];
        for entry in fs::read_dir(config_path.parent().unwrap())? {
            names.push(entry?.file_name().to_string_lossy().into_owned());
        }
        names.sort();
        Ok(names)
    }

    /// Written in place, the config was empty between being opened and written, so a read at that moment failed (and
    /// `read_or_recover` would have moved it aside for the default)
    #[test]
    fn a_config_read_while_it_is_written_is_whole() -> Result<(), anyhow::Error> {
        let (_dir, config_path) = home()?;
        let config = some_config()?;
        config.write(&config_path)?;
        let writer = {
            let config_path = config_path.clone();
            let config = config.clone();
            std::thread::spawn(move || -> Result<(), anyhow::Error> {
                for n in 0..500 {
                    if n % 2 == 0 { LocalConfig::default().write(&config_path)? } else { config.write(&config_path)? }
                }
                Ok(())
            })
        };
        let mut reads = 0;
        while !writer.is_finished() {
            let read = LocalConfig::read(&config_path)?;
            assert!(read == config || read == LocalConfig::default(), "{read:?}");
            reads += 1;
        }
        writer.join().unwrap()?;
        assert!(reads > 0);
        assert_eq!(folder(&config_path)?, ["config.json"]);
        Ok(())
    }

    /// Each write has a file of its own to rename, so writers at once never mix their configs
    #[test]
    fn writers_at_once_leave_one_whole_config() -> Result<(), anyhow::Error> {
        let (_dir, config_path) = home()?;
        let configs: Vec<LocalConfig> =
            (0..8).map(|n| LocalConfig { workspaces: vec![PathBuf::from(format!("/w/{n}"))], ..LocalConfig::default() }).collect();
        let writers: Vec<_> = configs
            .iter()
            .cloned()
            .map(|config| {
                let config_path = config_path.clone();
                std::thread::spawn(move || -> Result<(), anyhow::Error> {
                    for _ in 0..50 {
                        config.write(&config_path)?;
                    }
                    Ok(())
                })
            })
            .collect();
        for writer in writers {
            writer.join().unwrap()?;
        }
        assert!(configs.contains(&LocalConfig::read(&config_path)?));
        assert_eq!(folder(&config_path)?, ["config.json"]);
        Ok(())
    }

    /// Files beside the config, a new file a crashed write left behind among them, are left alone
    #[test]
    fn other_files_in_the_folder_are_left_alone() -> Result<(), anyhow::Error> {
        let (_dir, config_path) = home()?;
        fs::create_dir_all(config_path.parent().unwrap())?;
        let others = [".config.json.a1B2c3.tmp", "config.json.bak", "notes.txt"];
        for name in others {
            fs::write(config_path.with_file_name(name), name)?;
        }
        let config = some_config()?;
        config.write(&config_path)?;
        config.write(&config_path)?;
        assert_eq!(LocalConfig::read(&config_path)?, config);
        for name in others {
            assert_eq!(fs::read_to_string(config_path.with_file_name(name))?, name);
        }
        assert_eq!(folder(&config_path)?, [".config.json.a1B2c3.tmp", "config.json", "config.json.bak", "notes.txt"]);
        Ok(())
    }

    /// The new file is removed when it can't be renamed over the config
    #[test]
    fn a_write_that_fails_leaves_nothing_behind() -> Result<(), anyhow::Error> {
        let (_dir, config_path) = home()?;
        fs::create_dir_all(config_path.join("in the way"))?;
        assert!(some_config()?.write(&config_path).is_err());
        assert_eq!(folder(&config_path)?, ["config.json"]);
        assert!(config_path.join("in the way").is_dir());
        Ok(())
    }

    /// The new file goes beside the config, so its folder has to be writable, as for any new file
    #[cfg(unix)]
    #[test]
    fn a_config_in_a_folder_the_user_cannot_write_is_left_as_it_was() -> Result<(), anyhow::Error> {
        let (_dir, config_path) = home()?;
        let config = some_config()?;
        config.write(&config_path)?;
        let folder_path = config_path.parent().unwrap().to_path_buf();
        set_mode(&folder_path, 0o500)?;
        // A user who can write it anyway (root) can't check this
        let can_write = fs::write(folder_path.join("probe"), "").is_ok();
        let written = LocalConfig::default().write(&config_path);
        set_mode(&folder_path, 0o700)?;
        if can_write { return Ok(()); }
        assert!(written.is_err());
        assert_eq!(LocalConfig::read(&config_path)?, config);
        assert_eq!(folder(&config_path)?, ["config.json"]);
        Ok(())
    }
}

/// `resolved_path`, on any system
mod resolving {
    use super::*;

    /// Nothing is canonicalized, so the temporary folder's own path is kept as it is, though it can go through links
    /// (`/var` is one on macOS) or, on Windows, use short names
    #[test]
    fn a_path_that_is_not_a_link_is_unchanged() -> Result<(), anyhow::Error> {
        let (_dir, config_path) = home()?;
        assert_eq!(LocalConfig::resolved_path(&config_path)?, config_path);
        LocalConfig::default().write(&config_path)?;
        assert_eq!(LocalConfig::resolved_path(&config_path)?, config_path);
        Ok(())
    }

    #[test]
    fn a_relative_path_is_made_absolute() -> Result<(), anyhow::Error> {
        let resolved = LocalConfig::resolved_path(Path::new("not there/config.json"))?;
        assert!(resolved.is_absolute(), "{}", resolved.display());
        assert!(resolved.ends_with("not there/config.json"), "{}", resolved.display());
        Ok(())
    }

    /// A config another writer replaces while it's resolved still resolves to itself. On Windows, canonicalizing the
    /// file opened it, and once it was replaced the open handle's path was the old file's in `C:\$Extend\$Deleted`,
    /// whose folder `write` then tried to make (B40). Only Windows showed it.
    #[test]
    fn a_config_replaced_while_it_is_resolved_resolves_to_itself() -> Result<(), anyhow::Error> {
        let (_dir, config_path) = home()?;
        LocalConfig::default().write(&config_path)?;
        let expected = config_path.clone();

        let writer = {
            let config_path = config_path.clone();
            std::thread::spawn(move || -> Result<(), anyhow::Error> {
                for _ in 0..500 {
                    LocalConfig::default().write(&config_path)?;
                }
                Ok(())
            })
        };
        let (mut resolves, mut wrong) = (0, vec![]);
        while !writer.is_finished() {
            let resolved = LocalConfig::resolved_path(&config_path)?;
            if resolved != expected {
                wrong.push(resolved);
            }
            resolves += 1;
        }
        writer.join().unwrap()?;
        assert!(resolves > 0);
        assert!(wrong.is_empty(), "{} of {resolves} wrong, like {}", wrong.len(), wrong[0].display());
        Ok(())
    }

    /// The GUI watches the config's folder and shows paths, so it gets a plain one
    #[cfg(windows)]
    #[test]
    fn a_path_on_windows_is_not_verbatim() -> Result<(), anyhow::Error> {
        let (_dir, config_path) = home()?;
        for _ in 0..2 {
            let resolved = LocalConfig::resolved_path(&config_path)?;
            assert!(!resolved.to_string_lossy().starts_with(r"\\?\"), "{}", resolved.display());
            LocalConfig::default().write(&config_path)?;
        }
        Ok(())
    }
}

#[cfg(unix)]
mod links {
    use std::os::unix::fs::symlink;

    use super::*;

    /// Links to nothing yet (in a folder that's there), relative ones, and links to links are followed to the file
    /// they end at, which the write makes or replaces, and each link stays a link. A relative target is joined on to
    /// the link's folder as it is, `..` and all.
    #[rstest]
    #[case::to_a_file("/dotfiles/pvcs.json", true)]
    #[case::to_nothing_yet("/dotfiles/pvcs.json", false)]
    #[case::relative("../dotfiles/pvcs.json", true)]
    #[case::relative_to_nothing_yet("../dotfiles/pvcs.json", false)]
    #[case::to_a_link("/dotfiles/link.json", true)]
    fn a_config_that_is_a_link_is_written_where_it_ends(#[case] link_target: &str, #[case] target_exists: bool) -> Result<(), anyhow::Error> {
        let (dir, config_path) = home()?;
        let dotfiles = dir.path().join("dotfiles");
        fs::create_dir_all(&dotfiles)?;
        fs::create_dir_all(config_path.parent().unwrap())?;
        symlink("pvcs.json", dotfiles.join("link.json"))?;
        if target_exists {
            fs::write(dotfiles.join("pvcs.json"), "{}")?;
        }
        let link_target = match link_target.strip_prefix('/') {
            Some(under_dir) => dir.path().join(under_dir),
            None => PathBuf::from(link_target),
        };
        symlink(&link_target, &config_path)?;

        let expected = if link_target.is_relative() { config_path.parent().unwrap().join(&link_target) } else { dotfiles.join("pvcs.json") };
        assert_eq!(LocalConfig::resolved_path(&config_path)?, expected);
        let config = some_config()?;
        config.write(&config_path)?;
        assert_eq!(LocalConfig::resolved_path(&config_path)?, expected);
        assert_eq!(LocalConfig::read(&dotfiles.join("pvcs.json"))?, config);
        assert_eq!(LocalConfig::read(&config_path)?, config);
        assert!(fs::symlink_metadata(&config_path)?.file_type().is_symlink());
        assert!(fs::symlink_metadata(dotfiles.join("link.json"))?.file_type().is_symlink());
        let mut names: Vec<_> = fs::read_dir(&dotfiles)?.map(|entry| Ok(entry?.file_name())).collect::<Result<_, anyhow::Error>>()?;
        names.sort();
        assert_eq!(names, ["link.json", "pvcs.json"]);
        Ok(())
    }

    /// A `.pvcs` folder that's a link to one elsewhere is written through, the link kept. The path keeps the link,
    /// which the system follows.
    #[test]
    fn a_config_folder_that_is_a_link_is_written_through() -> Result<(), anyhow::Error> {
        let (dir, config_path) = home()?;
        let elsewhere = dir.path().join("elsewhere");
        fs::create_dir_all(&elsewhere)?;
        symlink(&elsewhere, config_path.parent().unwrap())?;

        assert_eq!(LocalConfig::resolved_path(&config_path)?, config_path);
        let config = some_config()?;
        config.write(&config_path)?;
        assert_eq!(LocalConfig::read(&elsewhere.join("config.json"))?, config);
        assert!(fs::symlink_metadata(config_path.parent().unwrap())?.file_type().is_symlink());
        Ok(())
    }

    /// When even the folder a link points into isn't there, the link is taken as the config, so the write replaces
    /// it with the file rather than making that folder
    #[test]
    fn a_link_into_a_folder_that_is_not_there_is_replaced() -> Result<(), anyhow::Error> {
        let (dir, config_path) = home()?;
        fs::create_dir_all(config_path.parent().unwrap())?;
        let missing = dir.path().join("missing").join("pvcs.json");
        symlink(&missing, &config_path)?;

        assert_eq!(LocalConfig::resolved_path(&config_path)?, config_path);
        let config = some_config()?;
        config.write(&config_path)?;
        assert!(fs::symlink_metadata(&config_path)?.file_type().is_file());
        assert_eq!(LocalConfig::read(&config_path)?, config);
        assert!(!dir.path().join("missing").exists());
        Ok(())
    }

    /// A config another writer makes or removes while it's resolved, with links on the way (macOS's `/var` is one),
    /// used to come back as `.../config.json/`, which can't be written, or with only some of the links resolved (B38),
    /// when the path was canonicalized. The `.pvcs` link's target goes through another link (`via`), so that showed on
    /// any system, not only where the temporary folder is under one. Now the path is never canonicalized, so the links
    /// stay in it.
    #[test]
    fn a_config_made_while_it_is_resolved_has_no_trailing_separator() -> Result<(), anyhow::Error> {
        let (dir, config_path) = home()?;
        let real = dir.path().join("real");
        fs::create_dir_all(real.join("elsewhere"))?;
        let via = dir.path().join("via");
        symlink(&real, &via)?;
        let elsewhere = via.join("elsewhere");
        symlink(&elsewhere, config_path.parent().unwrap())?;
        let expected = config_path.clone();

        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let churn = {
            let (target, stop) = (elsewhere.join("config.json"), stop.clone());
            std::thread::spawn(move || -> Result<(), anyhow::Error> {
                while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                    fs::write(&target, "{}")?;
                    fs::remove_file(&target)?;
                }
                Ok(())
            })
        };
        let mut wrong = vec![];
        for _ in 0..20_000 {
            let resolved = LocalConfig::resolved_path(&config_path)?;
            if resolved != expected || resolved.as_os_str().to_string_lossy().ends_with('/') {
                wrong.push(resolved);
            }
        }
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        churn.join().unwrap()?;
        assert!(wrong.is_empty(), "{} wrong, like {}", wrong.len(), wrong[0].display());
        Ok(())
    }

    #[test]
    fn links_in_a_loop_are_an_error() -> Result<(), anyhow::Error> {
        let (_dir, config_path) = home()?;
        fs::create_dir_all(config_path.parent().unwrap())?;
        let other = config_path.with_file_name("other.json");
        symlink(&other, &config_path)?;
        symlink(&config_path, &other)?;
        assert!(LocalConfig::resolved_path(&config_path).is_err());
        assert!(LocalConfig::default().write(&config_path).is_err());
        assert!(fs::symlink_metadata(&config_path)?.file_type().is_symlink());
        Ok(())
    }
}

/// The config lists the user's servers and workspaces, so only they can read it
#[cfg(unix)]
mod permissions {
    use super::*;

    #[test]
    fn a_new_config_is_private() -> Result<(), anyhow::Error> {
        let (_dir, config_path) = home()?;
        some_config()?.write(&config_path)?;
        assert_eq!(mode(&config_path)?, 0o600);
        Ok(())
    }

    #[test]
    fn a_config_written_as_the_default_is_private() -> Result<(), anyhow::Error> {
        let (_dir, config_path) = home()?;
        LocalConfig::read(&config_path)?;
        assert_eq!(mode(&config_path)?, 0o600);
        Ok(())
    }

    #[rstest]
    #[case::readable_by_everyone(0o644)]
    #[case::writable_by_everyone(0o666)]
    #[case::executable(0o755)]
    #[case::readable_by_the_group(0o640)]
    fn writing_makes_a_config_private(#[case] old_mode: u32) -> Result<(), anyhow::Error> {
        let (_dir, config_path) = home()?;
        LocalConfig::default().write(&config_path)?;
        set_mode(&config_path, old_mode)?;
        let config = some_config()?;
        config.write(&config_path)?;
        assert_eq!(mode(&config_path)?, 0o600);
        assert_eq!(LocalConfig::read(&config_path)?, config);
        Ok(())
    }

    /// Only writing tightens it: reading leaves it as it is
    #[test]
    fn reading_leaves_the_mode_alone() -> Result<(), anyhow::Error> {
        let (_dir, config_path) = home()?;
        some_config()?.write(&config_path)?;
        set_mode(&config_path, 0o644)?;
        LocalConfig::read(&config_path)?;
        LocalConfig::ensure_exists(&config_path)?;
        assert_eq!(mode(&config_path)?, 0o644);
        Ok(())
    }

    /// Even for a user who could write it anyway (root), since the write replaces the file rather than opening it
    #[test]
    fn a_read_only_config_is_an_error_and_left_as_it_was() -> Result<(), anyhow::Error> {
        let (_dir, config_path) = home()?;
        let config = some_config()?;
        config.write(&config_path)?;
        set_mode(&config_path, 0o400)?;
        let err = LocalConfig::default().write(&config_path).unwrap_err();
        // It names the file as resolved, which on macOS is under `/private/var`
        assert_eq!(err.to_string(), format!("Local config {} is read-only", LocalConfig::resolved_path(&config_path)?.display()));
        assert_eq!(mode(&config_path)?, 0o400);
        assert_eq!(LocalConfig::read(&config_path)?, config);
        Ok(())
    }

    /// A config kept elsewhere through a link (in a folder of dotfiles, say) stays there, and the link stays a link
    #[test]
    fn a_config_that_is_a_link_is_written_where_it_points() -> Result<(), anyhow::Error> {
        let (dir, config_path) = home()?;
        let target = dir.path().join("dotfiles").join("pvcs.json");
        fs::create_dir_all(target.parent().unwrap())?;
        fs::write(&target, "")?;
        set_mode(&target, 0o644)?;
        fs::create_dir_all(config_path.parent().unwrap())?;
        std::os::unix::fs::symlink(&target, &config_path)?;

        let config = some_config()?;
        config.write(&config_path)?;
        assert!(fs::symlink_metadata(&config_path)?.file_type().is_symlink());
        assert_eq!(mode(&target)?, 0o600);
        assert_eq!(LocalConfig::read(&target)?, config);
        Ok(())
    }
}

mod read_or_recover {
    use super::*;

    #[test]
    fn a_config_that_reads_is_returned_and_left_alone() -> Result<(), anyhow::Error> {
        let (_dir, config_path) = home()?;
        let config = some_config()?;
        config.write(&config_path)?;
        let before = fs::read(&config_path)?;
        assert_eq!(LocalConfig::read_or_recover(&config_path), config);
        assert_eq!(fs::read(&config_path)?, before);
        assert!(!backup_path(&config_path).exists());
        Ok(())
    }

    #[test]
    fn a_missing_config_is_the_default_and_is_written() -> Result<(), anyhow::Error> {
        let (_dir, config_path) = home()?;
        assert_eq!(LocalConfig::read_or_recover(&config_path), LocalConfig::default());
        assert_eq!(LocalConfig::read(&config_path)?, LocalConfig::default());
        assert!(!backup_path(&config_path).exists());
        Ok(())
    }

    /// The config is moved aside as it was, not rewritten: the GUI writes the default in its place
    #[test]
    fn a_config_that_is_not_a_config_is_moved_aside_for_the_default() -> Result<(), anyhow::Error> {
        for (name, bytes) in NOT_A_CONFIG {
            let (_dir, config_path) = home_with(bytes)?;
            assert_eq!(LocalConfig::read_or_recover(&config_path), LocalConfig::default(), "{name}");
            assert!(!config_path.exists(), "{name}");
            assert_eq!(fs::read(backup_path(&config_path))?, *bytes, "{name}");

            // The next read starts from the default and leaves the backup alone
            assert_eq!(LocalConfig::read(&config_path)?, LocalConfig::default(), "{name}");
            assert_eq!(fs::read(backup_path(&config_path))?, *bytes, "{name}");
        }
        Ok(())
    }

    #[test]
    fn a_newer_backup_replaces_an_older_one() -> Result<(), anyhow::Error> {
        let (_dir, config_path) = home_with(b"older")?;
        LocalConfig::read_or_recover(&config_path);
        fs::write(&config_path, "newer")?;
        assert_eq!(LocalConfig::read_or_recover(&config_path), LocalConfig::default());
        assert_eq!(fs::read_to_string(backup_path(&config_path))?, "newer");
        Ok(())
    }

    /// When the config can't be moved aside it's left where it is, and the default is still returned
    #[test]
    fn a_config_that_cannot_be_moved_aside_is_left_alone() -> Result<(), anyhow::Error> {
        let (_dir, config_path) = home_with(b"not json")?;
        let backup = backup_path(&config_path);
        fs::create_dir_all(backup.join("in the way"))?;
        assert_eq!(LocalConfig::read_or_recover(&config_path), LocalConfig::default());
        assert_eq!(fs::read(&config_path)?, b"not json");
        assert!(backup.join("in the way").is_dir());
        Ok(())
    }

    /// The backup may hold what the user would rather keep private, so it's made as private as the config
    #[cfg(unix)]
    #[rstest]
    #[case::readable_by_everyone(0o644)]
    #[case::writable_by_everyone(0o666)]
    #[case::already_private(0o600)]
    fn the_backup_is_private(#[case] old_mode: u32) -> Result<(), anyhow::Error> {
        let (_dir, config_path) = home_with(b"not json")?;
        set_mode(&config_path, old_mode)?;
        LocalConfig::read_or_recover(&config_path);
        assert_eq!(mode(&backup_path(&config_path))?, 0o600);
        assert_eq!(fs::read(backup_path(&config_path))?, b"not json");
        Ok(())
    }

    /// A config the user can't read is moved aside too, with its mode tightened so the user can read it again
    #[cfg(unix)]
    #[test]
    fn a_config_the_user_cannot_read_is_moved_aside() -> Result<(), anyhow::Error> {
        let (_dir, config_path) = home()?;
        let config = some_config()?;
        config.write(&config_path)?;
        set_mode(&config_path, 0o000)?;
        // A user who can read it anyway (root) can't check this
        if fs::read(&config_path).is_ok() { return Ok(()); }
        assert_eq!(LocalConfig::read_or_recover(&config_path), LocalConfig::default());
        assert!(!config_path.exists());
        assert_eq!(mode(&backup_path(&config_path))?, 0o600);
        assert_eq!(serde_json::from_slice::<LocalConfig>(&fs::read(backup_path(&config_path))?)?, config);
        Ok(())
    }
}
