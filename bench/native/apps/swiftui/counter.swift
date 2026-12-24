import SwiftUI

struct CounterView: View {
    @State private var count = 0

    var body: some View {
        VStack(spacing: 16) {
            Text(verbatim: "\(count)")
                .font(.system(size: 40).monospacedDigit())
                .accessibilityIdentifier("count")
            HStack(spacing: 8) {
                Button("Less") { count -= 1 }
                    .disabled(count == 0)
                    .accessibilityIdentifier("less")
                Button("More") { count += 1 }
                    .accessibilityIdentifier("more")
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}

@main struct CounterApp: App {
    var body: some Scene {
        Window("Counter", id: "counter") { CounterView() }
            .defaultSize(width: 800, height: 600)
    }
}
