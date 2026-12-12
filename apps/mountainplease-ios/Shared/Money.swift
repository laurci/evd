import Foundation

func money(_ cents: some BinaryInteger) -> String {
    (Double(cents) / 100).formatted(.number.precision(.fractionLength(2)))
}
