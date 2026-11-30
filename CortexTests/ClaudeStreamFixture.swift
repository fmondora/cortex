import Foundation

/// Fixture ridotta dall'output reale di Claude Code 2.1.332 (`-p --output-format stream-json
/// --verbose --include-partial-messages`): campi superflui tolti, struttura e ordine come
/// nell'originale (il blocco `assistant` arriva prima di `content_block_stop`).
enum ClaudeStreamFixture {
    static let sessionID = "fba32e28-2fd8-4a66-adc6-09f6e29ea229"

    static let lines: [String] = [
        #"{"type":"system","subtype":"hook_started","hook_id":"h1","hook_name":"SessionStart:startup","session_id":"fba32e28-2fd8-4a66-adc6-09f6e29ea229"}"#,
        #"{"type":"system","subtype":"hook_response","hook_id":"h1","output":"","session_id":"fba32e28-2fd8-4a66-adc6-09f6e29ea229"}"#,
        #"{"type":"system","subtype":"init","cwd":"/private/tmp/cortex-chat-fx","session_id":"fba32e28-2fd8-4a66-adc6-09f6e29ea229","tools":["Bash","Read","Glob","Grep"],"model":"claude-opus-5-5","permissionMode":"default","claude_code_version":"2.1.332"}"#,
        #"{"type":"system","subtype":"status","status":"requesting","session_id":"fba32e28-2fd8-4a66-adc6-09f6e29ea229"}"#,
        #"{"type":"stream_event","event":{"type":"message_start","message":{"model":"claude-opus-5-5","id":"msg_1","type":"message","role":"assistant","content":[]}},"session_id":"fba32e28-2fd8-4a66-adc6-09f6e29ea229","parent_tool_use_id":null}"#,
        #"{"type":"stream_event","event":{"type":"content_block_start","index":0,"content_block":{"type":"tool_use","id":"toolu_01Sv","name":"Bash","input":{}}},"session_id":"fba32e28-2fd8-4a66-adc6-09f6e29ea229","parent_tool_use_id":null}"#,
        #"{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":"{\"command\": \"ls -la"}},"session_id":"fba32e28-2fd8-4a66-adc6-09f6e29ea229","parent_tool_use_id":null}"#,
        #"{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":"\"}"}},"session_id":"fba32e28-2fd8-4a66-adc6-09f6e29ea229","parent_tool_use_id":null}"#,
        #"{"type":"assistant","message":{"model":"claude-opus-5-5","id":"msg_1","type":"message","role":"assistant","content":[{"type":"tool_use","id":"toolu_01Sv","name":"Bash","input":{"command":"ls -la","description":"Elenca i file nella cartella corrente"}}]},"parent_tool_use_id":null,"session_id":"fba32e28-2fd8-4a66-adc6-09f6e29ea229"}"#,
        #"{"type":"stream_event","event":{"type":"content_block_stop","index":0},"session_id":"fba32e28-2fd8-4a66-adc6-09f6e29ea229","parent_tool_use_id":null}"#,
        #"{"type":"stream_event","event":{"type":"message_delta","delta":{"stop_reason":"tool_use"}},"session_id":"fba32e28-2fd8-4a66-adc6-09f6e29ea229","parent_tool_use_id":null}"#,
        #"{"type":"stream_event","event":{"type":"message_stop"},"session_id":"fba32e28-2fd8-4a66-adc6-09f6e29ea229","parent_tool_use_id":null}"#,
        #"{"type":"rate_limit_event","rate_limit_info":{"status":"allowed","resetsAt":1796024400,"rateLimitType":"five_hour"},"session_id":"fba32e28-2fd8-4a66-adc6-09f6e29ea229"}"#,
        #"{"type":"user","message":{"role":"user","content":[{"tool_use_id":"toolu_01Sv","type":"tool_result","content":"total 8\ndrwxr-xr-x  4 utente  wheel  128 .\n-rw-r--r--  1 utente  wheel    3 a.txt","is_error":false}]},"parent_tool_use_id":null,"session_id":"fba32e28-2fd8-4a66-adc6-09f6e29ea229"}"#,
        #"{"type":"stream_event","event":{"type":"message_start","message":{"id":"msg_2","type":"message","role":"assistant","content":[]}},"session_id":"fba32e28-2fd8-4a66-adc6-09f6e29ea229","parent_tool_use_id":null}"#,
        #"{"type":"stream_event","event":{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}},"session_id":"fba32e28-2fd8-4a66-adc6-09f6e29ea229","parent_tool_use_id":null}"#,
        #"{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Nella cartella c'è"}},"session_id":"fba32e28-2fd8-4a66-adc6-09f6e29ea229","parent_tool_use_id":null}"#,
        #"{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":" un solo file, `a.txt`."}},"session_id":"fba32e28-2fd8-4a66-adc6-09f6e29ea229","parent_tool_use_id":null}"#,
        #"{"type":"assistant","message":{"id":"msg_2","type":"message","role":"assistant","content":[{"type":"text","text":"Nella cartella c'è un solo file, `a.txt`."}]},"parent_tool_use_id":null,"session_id":"fba32e28-2fd8-4a66-adc6-09f6e29ea229"}"#,
        #"{"type":"stream_event","event":{"type":"content_block_stop","index":0},"session_id":"fba32e28-2fd8-4a66-adc6-09f6e29ea229","parent_tool_use_id":null}"#,
        #"{"type":"stream_event","event":{"type":"message_stop"},"session_id":"fba32e28-2fd8-4a66-adc6-09f6e29ea229","parent_tool_use_id":null}"#,
        #"{"type":"result","subtype":"success","is_error":false,"duration_ms":6108,"duration_api_ms":3875,"num_turns":2,"result":"Nella cartella c'è un solo file, `a.txt`.","stop_reason":"end_turn","session_id":"fba32e28-2fd8-4a66-adc6-09f6e29ea229","total_cost_usd":0.21488,"permission_denials":[],"terminal_reason":"completed"}"#,
    ]

    static var data: Data { Data((lines.joined(separator: "\n") + "\n").utf8) }
}
