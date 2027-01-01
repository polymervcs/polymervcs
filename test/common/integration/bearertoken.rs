//! `bearer_token`: the signed in person's access token, unless the process was given a service token.

use common::{
    auth::{loginsession::LoginSession, validation::serverurl::ServerUrl},
    client::{
        bearertoken::{bearer_token, use_service_token},
        sessionstore::save_session,
    },
    testing::{TestHome, workspace::TEST_SERVER_URL},
};
use jiff::{SignedDuration, Timestamp};
use rstest::rstest;

#[tokio::test]
async fn a_service_token_is_used_instead_of_the_session() -> Result<(), anyhow::Error> {
    let _home = TestHome::install()?;
    let server_url = ServerUrl::try_new(TEST_SERVER_URL)?;
    let session = LoginSession {
        access_token: "access".to_owned(),
        expires_at: Timestamp::now() + SignedDuration::from_hours(1),
        ..LoginSession::default()
    };
    save_session(&server_url, &session).await?;
    assert_eq!(bearer_token(&server_url).await?, "access");

    use_service_token(" pvcs_first\r\n")?;
    assert_eq!(bearer_token(&server_url).await?, "pvcs_first");

    let err = use_service_token("pvcs_second").unwrap_err();
    assert_eq!(err.to_string(), "This process already has a service token");
    assert_eq!(bearer_token(&server_url).await?, "pvcs_first");
    Ok(())
}

#[rstest]
#[case::empty("")]
#[case::an_access_token("eyJhbGciOiJIUzI1NiJ9.e30.signature")]
#[case::a_variable_that_did_not_expand("$PVCS_TOKEN")]
#[tokio::test]
async fn what_is_not_a_service_token_is_refused_without_showing_it(#[case] token: &str) -> Result<(), anyhow::Error> {
    let _home = TestHome::install()?;
    let err = use_service_token(token).unwrap_err();
    assert_eq!(err.to_string(), "The service token is invalid: it should start with pvcs_");

    let err = bearer_token(&ServerUrl::try_new(TEST_SERVER_URL)?).await.unwrap_err();
    assert_eq!(err.to_string(), format!("You are not signed in to {TEST_SERVER_URL}"));
    Ok(())
}
