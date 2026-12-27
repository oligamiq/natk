  {{P1_FILE_DATA}}
  ;; Explicit fixed canonical transfer arena [4096,8192); one command.
  (global $next (mut i32) (i32.const 4096))
  (func (export "realloc") (param $old i32) (param $old-size i32) (param $align i32) (param $size i32) (result i32)
    (local $p i32)
    (if (i32.eqz (local.get $size)) (then (return (i32.const 0))))
    (if (i32.or (local.get $old) (local.get $old-size)) (then unreachable))
    (if (i32.gt_u (local.get $size) (i32.const 4096)) (then unreachable))
    (local.set $p (i32.and (i32.add (global.get $next) (i32.sub (local.get $align) (i32.const 1))) (i32.sub (i32.const 0) (local.get $align))))
    (if (i32.gt_u (i32.add (local.get $p) (local.get $size)) (i32.const 8192)) (then unreachable))
    (global.set $next (i32.add (local.get $p) (local.get $size)))
    (local.get $p))
