(local $fd i32) (local $failed i32) (local $close-error i32)
(if (call $open (i32.const 3) (i32.const 0) (i32.const 128) (i32.const {{PATH_LEN}}) (i32.const 5) (i64.const 134217808) (i64.const 0) (i32.const 0) (i32.const 144)) (then (call $exit (i32.const 1)) unreachable))
(local.set $fd (i32.load (i32.const 144))) (local.set $failed (call $write-all (local.get $fd))) (if (i32.eqz (local.get $failed)) (then (local.set $failed (call $sync (local.get $fd))))) (local.set $close-error (call $close (local.get $fd))) (local.set $failed (i32.or (local.get $failed) (local.get $close-error)))
