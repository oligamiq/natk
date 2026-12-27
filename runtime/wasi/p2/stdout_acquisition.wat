  (import "wasi:cli/stdout@0.2.12" (instance $stdout
    (alias outer 1 $out (type $outer-out))
    (export "output-stream" (type $out (eq $outer-out)))
    (type $own-out (own $out))
    (export "get-stdout" (func (result $own-out)))))
  (alias export $stdout "get-stdout" (func $get))
