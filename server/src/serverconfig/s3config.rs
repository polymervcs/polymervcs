use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct S3 {
    pub endpoint: String,
    pub bucket_name: String,    
    pub access_key_id: String,
    pub secret_access_key: String,
    pub region: Option<String>,
    pub prefix: Option<String>,
}

impl S3 {
    pub fn new(endpoint: Option<String>, bucket_name: Option<String>, access_key_id: Option<String>, secret_access_key: Option<String>, region: Option<String>, prefix: Option<String>,) -> Option<S3> {
        match(endpoint, bucket_name, access_key_id, secret_access_key) {
            (None, None, None, None) => None,
            (None, _, _, _) => panic!("S3 Endpoint must be defined as an environment variable or CLI argument"),
            (_, None, _, _) => panic!("S3 Bucket Name must be defined as an environment variable or CLI argument"),
            (_, _, None, _) => panic!("S3 Access Key ID must be defined as an environment variable or CLI argument"),
            (_, _, _, None) => panic!("S3 Secret Access Key must be defined as an environment variable or CLI argument"),
            (Some(endpoint), Some(bucket_name), Some(access_key_id), Some(secret_access_key)) => {
                Some(Self { endpoint, bucket_name, access_key_id, secret_access_key, region, prefix })
            },
        }
    }    
}