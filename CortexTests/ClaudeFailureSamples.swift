import Foundation

/// Uscite VERE di Claude Code 2.1.332, catturate a mano il 30/11/2026 in /tmp/cortex-v11-fx con
/// prompt banali (campioni ripuliti in /tmp/cortex-v11-campioni/fixture: solo i campi utili,
/// nessun token). Gli id di sessione originali sono sostituiti da `__SID__` dove lo script finto
/// li rimpiazza con il suo.
enum ClaudeFailureSamples {
    static let placeholder = "__SID__"

    /// `claude -p … --resume <uuid inesistente>`: exit 1, questa riga su stderr…
    static let resumeMissingStderr = "No conversation found with session ID: __SID__"
    /// …e questo `result` su stdout.
    static let resumeMissingResult = #"{"type":"result","subtype":"error_during_execution","duration_ms":0,"duration_api_ms":0,"is_error":true,"num_turns":0,"stop_reason":null,"session_id":"__SID__","total_cost_usd":0,"permission_denials":[],"errors":["No conversation found with session ID: __SID__"]}"#

    /// `claude -p … --session-id <uuid di una sessione esistente>`: exit 1, solo stderr, nessun JSON.
    static let sessionInUseStderr = "Error: Session ID __SID__ is already in use."

    /// Senza login (`CLAUDE_CONFIG_DIR` vuota): init, `assistant` d'errore dell'API, `result`
    /// con `is_error`, exit 1.
    static let notLoggedIn = [
        #"{"type":"system","subtype":"init","cwd":"/private/tmp/cortex-v11-fx","session_id":"__SID__","tools":["Read"],"model":"claude-opus-5-5","permissionMode":"default","claude_code_version":"2.1.332","apiKeySource":"none"}"#,
        #"{"type":"assistant","message":{"model":"<synthetic>","id":"ee7db753-606a-4b75-a184-0eab107b2a6d","type":"message","role":"assistant","content":[{"type":"text","text":"Not logged in · Please run /login"}],"stop_reason":"stop_sequence"},"parent_tool_use_id":null,"session_id":"__SID__","error":"authentication_failed","is_api_error_message":true}"#,
        #"{"type":"result","subtype":"success","is_error":true,"num_turns":1,"result":"Not logged in · Please run /login","stop_reason":"stop_sequence","session_id":"__SID__","total_cost_usd":0,"permission_denials":[],"terminal_reason":"api_error"}"#,
    ]

    static func lines(_ lines: [String], sessionID: String) -> [String] {
        lines.map { $0.replacingOccurrences(of: placeholder, with: sessionID) }
    }
}
