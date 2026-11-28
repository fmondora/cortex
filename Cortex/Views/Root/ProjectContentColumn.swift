import SwiftUI

/// Colonna centrale: selettore di sezione + elenco della sezione corrente.
struct ProjectContentColumn: View {
    let project: Project

    @Environment(NavigationModel.self) private var navigation

    var body: some View {
        @Bindable var navigation = navigation

        VStack(spacing: 0) {
            Picker("Sezione", selection: $navigation.section) {
                ForEach(ProjectSection.allCases) { section in
                    Label(section.title, systemImage: section.systemImage)
                        .labelStyle(.iconOnly)
                        .help("\(section.title) (⌘\(String(section.shortcutDigit)))")
                        .tag(section)
                }
            }
            .pickerStyle(.segmented)
            .labelsHidden()
            .padding(.horizontal, 12)
            .padding(.vertical, 8)

            Divider()

            switch navigation.section {
            case .knowledge: KnowledgeListView(project: project)
            case .sessions: SessionListView(project: project)
            case .conversations: ConversationListView(project: project)
            case .attentions: AttentionListView(project: project)
            }
        }
        .navigationTitle(project.name)
        .navigationSubtitle(navigation.section.title)
    }
}
