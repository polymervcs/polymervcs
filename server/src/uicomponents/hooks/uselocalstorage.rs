use dioxus::prelude::*;
use serde::{de::DeserializeOwned, Serialize};
use gloo_storage::{LocalStorage, Storage};

#[allow(clippy::needless_return)]
pub fn use_local_storage<T: Serialize + DeserializeOwned + Default + 'static>(
    key: String,
    init: Option<T>,
) -> UseLocalStorage<T> {
    let default_key = key.clone();
    let mut state = use_signal(move || {
        StorageEntry {
            key:default_key,
            value: init,
            loaded: false,
        }
    });
    use_effect(move || {
        state.set(StorageEntry {
            key: key.clone(),
            value: LocalStorage::get(&key).ok(),
            loaded: true,
        });
    });

    UseLocalStorage { inner: state }
}

struct StorageEntry<T> {
    key: String,
    value: Option<T>,
    loaded: bool,
}

pub struct UseLocalStorage<T: 'static> {
    inner: Signal<StorageEntry<T>>,
}

impl<T> Clone for UseLocalStorage<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for UseLocalStorage<T> {}

impl<T: Serialize + DeserializeOwned + Clone + PartialEq + 'static> UseLocalStorage<T> {
    #[inline]
    pub fn get(&self) -> Option<T> {
        self.inner.read().value.clone()
    }

    #[inline]
    pub fn loaded(&self) -> bool {
        self.inner.read().loaded
    }

    #[inline]
    pub fn set(&mut self, value: Option<T>) {
        let mut inner = self.inner.write();
        // The value is kept for this page either way; the browser may have no room, or no storage at all
        if let Err(err) = LocalStorage::set(inner.key.as_str(), &value) {
            warn!("Couldn't save {} in the browser's local storage: {err}", inner.key);
        }
        inner.value = value;
        inner.loaded = true;
    }

    #[inline]
    pub fn reload(&mut self) -> Option<T> {
        let key = self.inner.read().key.clone();
        let value: Option<T> = LocalStorage::get(&key).ok();
        let changed = self.inner.read().value != value;

        if changed {
            let mut inner = self.inner.write();
            inner.value = value.clone();
            inner.loaded = true;
        }

        value
    }
}