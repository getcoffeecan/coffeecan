#!/usr/bin/env python3
"""Makes the generated Kotlin bindings compile.

The core's error carries its text in a field called `message`. In Kotlin an
exception already has a `message`, and the generated class declares both,
which does not compile. Here the field becomes `reason`, and the exception's
own `message` is that text, so `error.message` reads as it does in Swift.
Run by scripts/build-android.sh on the file it has just generated.
"""
import pathlib
import sys

path = pathlib.Path(sys.argv[1])
lines = path.read_text().split("\n")
start = next(i for i, line in enumerate(lines) if line.startswith("sealed class CoffeeCanException"))
converter = next(i for i, line in enumerate(lines) if "object FfiConverterTypeCoffeeCanError" in line)
end = next(i for i in range(converter + 1, len(lines)) if lines[i] == "}")
for i in range(start, end + 1):
    lines[i] = (lines[i]
                .replace("val `message`: kotlin.String", "val reason: kotlin.String")
                .replace('get() = "message=${ `message` }"', "get() = reason")
                .replace("value.`message`", "value.reason"))
assert not any("`message`" in line for line in lines[start:end + 1]), "the error type still has a field called message"
path.write_text("\n".join(lines))
