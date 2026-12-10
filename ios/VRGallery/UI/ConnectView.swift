import SwiftUI
import AVFoundation

/// Pairing: scan the code VR Gallery shows on the PC (Settings > Phone access), or paste its link.
struct ConnectView: View {
    @EnvironmentObject var model: AppModel
    @State private var pasted = ""
    @State private var error: String?
    @State private var busy = false
    @State private var appeared = false

    var body: some View {
        VStack(spacing: 0) {
            Spacer(minLength: 40)
            Image("Logo")
                .resizable()
                .interpolation(.high)
                .frame(width: 96, height: 96)
                .shadow(color: Theme.accent.opacity(0.35), radius: 24, y: 8)
                .scaleEffect(appeared ? 1 : 0.85)
                .opacity(appeared ? 1 : 0)
            Text("VR Gallery")
                .font(.system(size: 34, weight: .bold))
                .padding(.top, 18)
            Text(model.status == .refused
                 ? "This phone's link is no longer valid -- a new one was made on the PC. Scan the code again."
                 : "Your VRChat photos from the PC, on your phone.")
                .font(.body)
                .foregroundStyle(Theme.dim)
                .multilineTextAlignment(.center)
                .padding(.horizontal, 32)
                .padding(.top, 6)

            VStack(alignment: .leading, spacing: 14) {
                step("1", "On the PC, open VR Gallery > Settings > Phone access.")
                step("2", "Tick “Let my phone browse the library over Wi-Fi”.")
                step("3", "Scan the QR code it shows.")
            }
            .padding(20)
            .card(22)
            .padding(.horizontal, 20)
            .padding(.top, 28)

            Spacer(minLength: 24)

            GlassGroup {
                VStack(spacing: 12) {
                    GlassPillButton(title: "Scan QR code", systemName: "qrcode.viewfinder", prominent: true) {
                        model.showScanner = true
                    }
                    HStack(spacing: 10) {
                        TextField("…or paste the link", text: $pasted)
                            .textInputAutocapitalization(.never)
                            .autocorrectionDisabled()
                            .keyboardType(.URL)
                            .submitLabel(.go)
                            .onSubmit(connectPasted)
                            .padding(.horizontal, 16)
                            .frame(height: 48)
                            .glassSurface(Capsule())
                        GlassIconButton(systemName: busy ? "hourglass" : "arrow.right", size: 48, label: "Connect",
                                        action: connectPasted)
                    }
                }
            }
            .padding(.horizontal, 20)

            if let error {
                Text(error)
                    .font(.footnote)
                    .foregroundStyle(Theme.danger)
                    .multilineTextAlignment(.center)
                    .padding(.horizontal, 28)
                    .padding(.top, 12)
                    .transition(.opacity)
            }
            Spacer(minLength: 30)
        }
        .onAppear { withAnimation(Theme.spring.delay(0.05)) { appeared = true } }
    }

    private func step(_ n: String, _ text: String) -> some View {
        HStack(alignment: .top, spacing: 12) {
            Text(n)
                .font(.footnote.weight(.bold))
                .foregroundStyle(Theme.onAccent)
                .frame(width: 22, height: 22)
                .background(Theme.accent, in: Circle())
            Text(text).font(.subheadline).fixedSize(horizontal: false, vertical: true)
        }
    }

    private func connectPasted() {
        let text = pasted.isEmpty ? (UIPasteboard.general.string ?? "") : pasted
        guard !text.isEmpty, !busy else { return }
        busy = true
        Task {
            let err = await model.use(text)
            busy = false
            withAnimation { error = err }
        }
    }
}

// MARK: - the QR scanner

final class QRScannerController: UIViewController, AVCaptureMetadataOutputObjectsDelegate {
    var onCode: ((String) -> Void)?
    private let session = AVCaptureSession()
    private let queue = DispatchQueue(label: "vrgallery.qr")
    private var preview: AVCaptureVideoPreviewLayer?
    private var done = false

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .black
        let pl = AVCaptureVideoPreviewLayer(session: session)
        pl.videoGravity = .resizeAspectFill
        view.layer.addSublayer(pl)
        preview = pl
        queue.async { [weak self] in self?.setup() }
    }

    private func setup() {
        session.beginConfiguration()
        if let dev = AVCaptureDevice.default(.builtInWideAngleCamera, for: .video, position: .back),
           let input = try? AVCaptureDeviceInput(device: dev), session.canAddInput(input) {
            session.addInput(input)
            let out = AVCaptureMetadataOutput()
            if session.canAddOutput(out) {
                session.addOutput(out)
                out.setMetadataObjectsDelegate(self, queue: .main)
                out.metadataObjectTypes = [.qr]
            }
        }
        session.commitConfiguration()
        session.startRunning()
    }

    override func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        preview?.frame = view.bounds
    }

    override func viewWillDisappear(_ animated: Bool) {
        super.viewWillDisappear(animated)
        queue.async { [session] in session.stopRunning() }
    }

    func metadataOutput(_ output: AVCaptureMetadataOutput, didOutput metadataObjects: [AVMetadataObject],
                        from connection: AVCaptureConnection) {
        guard !done,
              let s = (metadataObjects.first as? AVMetadataMachineReadableCodeObject)?.stringValue,
              PCLink(s) != nil else { return }
        done = true
        onCode?(s)
    }

    func rearm() { done = false }
}

struct QRScannerView: UIViewControllerRepresentable {
    var onCode: (String) -> Void
    var rearm: Int

    func makeUIViewController(context: Context) -> QRScannerController {
        let vc = QRScannerController()
        vc.onCode = onCode
        return vc
    }

    func updateUIViewController(_ vc: QRScannerController, context: Context) {
        if context.coordinator.rearm != rearm {
            context.coordinator.rearm = rearm
            vc.rearm()
        }
    }

    func makeCoordinator() -> Coordinator { Coordinator() }
    final class Coordinator { var rearm = 0 }
}

struct ScannerScreen: View {
    @EnvironmentObject var model: AppModel
    @State private var message: String?
    @State private var checking = false
    @State private var rearm = 0

    var body: some View {
        ZStack {
            QRScannerView(onCode: { code in
                checking = true
                Task {
                    let err = await model.use(code)
                    checking = false
                    if let err {
                        withAnimation { message = err }
                        rearm += 1          // look again
                    }
                }
            }, rearm: rearm)
            .ignoresSafeArea()

            RoundedRectangle(cornerRadius: 34, style: .continuous)
                .strokeBorder(Color.white.opacity(0.85), lineWidth: 3)
                .frame(width: 250, height: 250)
                .shadow(color: .black.opacity(0.4), radius: 12)
                .overlay {
                    if checking { ProgressView().controlSize(.large).tint(.white) }
                }

            VStack {
                HStack {
                    Spacer()
                    GlassIconButton(systemName: "xmark", size: 44, label: "Close") { model.showScanner = false }
                }
                .padding(.horizontal, 20)
                .padding(.top, 12)
                Spacer()
                VStack(spacing: 6) {
                    Text(message == nil ? "Scan the code in VR Gallery" : "That did not work")
                        .font(.headline)
                    Text(message ?? "On your PC: Settings > Phone access. The code is in that card.")
                        .font(.footnote)
                        .foregroundStyle(Theme.dim)
                        .multilineTextAlignment(.center)
                }
                .padding(.horizontal, 22)
                .padding(.vertical, 16)
                .glassSurface(RoundedRectangle(cornerRadius: 24, style: .continuous))
                .padding(.horizontal, 24)
                .padding(.bottom, 30)
            }
        }
        .preferredColorScheme(.dark)
    }
}
