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
        }
    });
    use_effect(move || {        
        state.set(StorageEntry {
            key: key.clone(),
            value: LocalStorage::get(&key).ok(),
        });
    });

    UseLocalStorage { inner: state }
}

struct StorageEntry<T> {
    key: String,
    value: Option<T>,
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
    pub fn get(&self) -> Option<T> {
        self.inner.read().value.clone()
    }

    pub fn set(&mut self, value: Option<T>) {
        let mut inner = self.inner.write();
        LocalStorage::set(inner.key.as_str(), &value).unwrap();
        inner.value = value;
    }

    pub fn reload(&mut self) -> Option<T> {
        let key = self.inner.read().key.clone();
        let value: Option<T> = LocalStorage::get(&key).ok();
        let changed = self.inner.read().value != value;

        if changed {
            self.inner.write().value = value.clone();
        }

        value
    }
}