(local.set $requested (call $policy (i64.extend_i32_u (local.get $sent)) (i64.const {{LEN}}))) (br_if $done (i64.eqz (local.get $requested)))
(if (i64.gt_u (local.get $requested) (i64.extend_i32_u (i32.sub (i32.const {{LEN}}) (local.get $sent)))) (then (return (i32.const 1))))
