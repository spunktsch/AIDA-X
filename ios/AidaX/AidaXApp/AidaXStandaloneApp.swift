import Combine
import SwiftUI

@main
struct AidaXStandaloneApp: App {
    @StateObject private var audioManager = AidaStandaloneAudioManager()
    @StateObject private var viewModel = AidaViewModel()

    var body: some Scene {
        WindowGroup {
            AidaAmpHeadView(viewModel: viewModel, standaloneAudio: audioManager)
                .onReceive(audioManager.$audioUnit) { unit in
                    if let unit {
                        viewModel.attach(audioUnit: unit, standaloneAudio: audioManager)
                    }
                }
        }
    }
}
