import SwiftUI

struct MCPServerDetailView: View {
    let server: MCPServer

    @Environment(\.designTokens) private var tokens

    var body: some View {
        Form {
            Section {
                LabeledContent("Nome", value: server.name)
                LabeledContent("Stato") {
                    StatusPill(text: server.status.label, color: server.status.colorToken(tokens))
                }
                LabeledContent("Comando") {
                    Text(server.command).font(.body.monospaced()).textSelection(.enabled)
                }
            }
            Section("Argomenti") {
                if server.arguments.isEmpty {
                    Text("Nessun argomento").foregroundStyle(.secondary)
                } else {
                    ForEach(Array(server.arguments.enumerated()), id: \.offset) { _, argument in
                        Text(argument)
                            .font(.body.monospaced())
                            .textSelection(.enabled)
                    }
                }
            }
            Section {
                Text(server.commandLine)
                    .font(.callout.monospaced())
                    .textSelection(.enabled)
            } header: {
                Text("Riga di comando")
            } footer: {
                StubNotice(text: "Server di esempio: Cortex non avvia ancora processi MCP.")
            }
        }
        .formStyle(.grouped)
        .navigationTitle(server.name)
    }
}
