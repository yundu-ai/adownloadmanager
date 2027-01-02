use adm_ipc::MessageBody;

#[test]
fn shutdown_daemon_round_trips_as_a_control_message() {
    let encoded = serde_json::to_string(&MessageBody::ShutdownDaemon).unwrap();
    assert_eq!(encoded, r#"{"type":"shutdown_daemon"}"#);
    let decoded: MessageBody = serde_json::from_str(&encoded).unwrap();
    assert!(matches!(decoded, MessageBody::ShutdownDaemon));
}
