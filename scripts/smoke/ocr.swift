// Reads the text in a picture and prints one line for each piece found:
//   <x> <y> <text>     x and y are the middle of the text, in the picture's own pixels from its top left.
// Used by scripts/smoke.sh to check what a screen shows without help from the app.
import AppKit
import Vision

guard CommandLine.arguments.count == 2,
      let image = NSImage(contentsOfFile: CommandLine.arguments[1]),
      let picture = image.cgImage(forProposedRect: nil, context: nil, hints: nil)
else {
    FileHandle.standardError.write("usage: ocr picture.png\n".data(using: .utf8)!)
    exit(2)
}
let request = VNRecognizeTextRequest()
request.recognitionLevel = .accurate
request.usesLanguageCorrection = false
try VNImageRequestHandler(cgImage: picture).perform([request])
let (width, height) = (Double(picture.width), Double(picture.height))
for found in request.results ?? [] {
    guard let best = found.topCandidates(1).first else { continue }
    let box = found.boundingBox
    print(Int(box.midX * width), Int((1 - box.midY) * height), best.string)
}
