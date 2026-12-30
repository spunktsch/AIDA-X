import AudioToolbox
import CoreAudioKit
import SwiftUI
import UIKit

/// AUv3 view controller & `AUAudioUnitFactory` hosting `AidaAmpHeadView` inside a
/// `UIHostingController` for hosts such as GarageBand, Logic Pro for iPad, Cubasis, and AUM (`TICKET-011`).
@objc(AidaAudioUnitViewController)
public final class AidaAudioUnitViewController: AUViewController, AUAudioUnitFactory {
    private var audioUnit: AidaAudioUnit?
    private var viewModel: AidaViewModel?
    private var hostingController: UIHostingController<AidaAmpHeadView>?

    public override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = UIColor(red: 0x12 / 255.0, green: 0x12 / 255.0, blue: 0x10 / 255.0, alpha: 1.0)
        preferredContentSize = CGSize(width: 960, height: 540)
        installHostingViewIfNeeded()
        if let unit = audioUnit {
            viewModel?.attach(audioUnit: unit, standaloneAudio: nil)
        }
    }

    public func createAudioUnit(with componentDescription: AudioComponentDescription) throws -> AUAudioUnit {
        let unit = try AidaAudioUnit(componentDescription: componentDescription, options: [])
        self.audioUnit = unit
        DispatchQueue.main.async { [weak self] in
            guard let self else { return }
            self.installHostingViewIfNeeded()
            self.viewModel?.attach(audioUnit: unit, standaloneAudio: nil)
        }
        return unit
    }

    @MainActor
    private func installHostingViewIfNeeded() {
        guard hostingController == nil, isViewLoaded else { return }
        let vm = viewModel ?? AidaViewModel()
        self.viewModel = vm

        let rootView = AidaAmpHeadView(viewModel: vm, standaloneAudio: nil)
        let host = UIHostingController(rootView: rootView)
        host.view.translatesAutoresizingMaskIntoConstraints = false
        host.view.backgroundColor = .clear

        addChild(host)
        view.addSubview(host.view)
        NSLayoutConstraint.activate([
            host.view.leadingAnchor.constraint(equalTo: view.leadingAnchor),
            host.view.trailingAnchor.constraint(equalTo: view.trailingAnchor),
            host.view.topAnchor.constraint(equalTo: view.topAnchor),
            host.view.bottomAnchor.constraint(equalTo: view.bottomAnchor)
        ])
        host.didMove(toParent: self)
        self.hostingController = host
    }
}
