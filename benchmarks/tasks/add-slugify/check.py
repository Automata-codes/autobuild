from textutil import slugify

assert slugify("Hello, World!") == "hello-world", slugify("Hello, World!")
assert slugify("  Trim   Me  ") == "trim-me", slugify("  Trim   Me  ")
assert slugify("C++ & Rust") == "c-rust", slugify("C++ & Rust")
assert slugify("") == ""
assert slugify("already-slugged") == "already-slugged"
print("PASS")
