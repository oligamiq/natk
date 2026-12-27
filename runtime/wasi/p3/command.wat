;; Native WASI 0.3.0 command lowering for one finite stdout operation.
;; Data substitution is escaped UTF-8 bytes; length is the byte count.
;; Success/residual substitutions are the checked nominal source enum indices.
;; One fixed transfer page, no memory growth, allocator or guest spill stack.
;; Mutable globals are the explicit one-interest continuation; backpressure
;; protects them and the future result buffer from overlapping invocations.
(component
  {{P3_ACQUISITION}}
  (type $run-result (result))
  (core module $memory-module
    (memory (export "memory") 1 1)
    (data (i32.const 0) "{{DATA}}"){{P3_FILE_MEMORY}})
  (core instance $memory-instance (instantiate $memory-module))
  (alias core export $memory-instance "memory" (core memory $mem))
  (core func $write-lower (canon lower (func $write)))
  {{P3_FILE_LOWER}}
  (core func $stream-new (canon stream.new $s))
  (core func $stream-write (canon stream.write $s (memory $mem) async))
  (core func $stream-cancel (canon stream.cancel-write $s))
  (core func $task-cancel (canon task.cancel))
  (core func $stream-drop (canon stream.drop-writable $s))
  (core func $future-read (canon future.read $f (memory $mem) {{P3_FUTURE_OPTS}} async))
  (core func $future-drop (canon future.drop-readable $f))
  (core func $wset-new (canon waitable-set.new))
  (core func $wset-drop (canon waitable-set.drop))
  (core func $join (canon waitable.join))
  (core func $task-return (canon task.return (result $run-result)))
  (core func $bp-inc (canon backpressure.inc))
  (core func $bp-dec (canon backpressure.dec))
  (core module $program
    (import "" "memory" (memory 1 1))
    (import "" "open-stream" (func $new (result i64)))
    {{P3_WRITE_IMPORT}}
    {{P3_FILE_IMPORTS}}
    (import "" "stream-write" (func $write (param i32 i32 i32) (result i32)))
    (import "" "stream-cancel" (func $cancel-s (param i32) (result i32)))
    (import "" "task-cancel" (func $task-cancel))
    (import "" "stream-drop" (func $drop-s (param i32)))
    (import "" "future-read" (func $read (param i32 i32) (result i32)))
    (import "" "future-drop" (func $drop-f (param i32)))
    (import "" "waitable-new" (func $new-set (result i32)))
    (import "" "waitable-drop" (func $drop-set (param i32)))
    (import "" "join" (func $join (param i32 i32)))
    (import "" "task-return" (func $return (param i32)))
    (import "" "backpressure-inc" (func $bp-inc))
    (import "" "backpressure-dec" (func $bp-dec))
    (global $stream (mut i32) (i32.const 0))
    (global $future (mut i32) (i32.const 0))
    (global $set (mut i32) (i32.const 0))
    (global $sent (mut i32) (i32.const 0))
    (global $phase (mut i32) (i32.const 0))
    (global $cancelled (mut i32) (i32.const 0))
    {{P3_GLOBAL}}
    {{P3_FILE_GLOBALS}}
    {{POLICY}}
    ;; Source Result tags are resolved from its ordinary nominal Try declaration.
    ;; Only the unit-result discriminator is observable at the WASI command boundary.
    (func $source-tag (param $failed i32) (result i32)
      (if (result i32) (local.get $failed)
        (then (i32.const {{ERR}})) (else (i32.const {{OK}}))))

    (func $wait (param $handle i32) (result i32)
      (if (i32.eqz (global.get $set)) (then (global.set $set (call $new-set))))
      (call $join (local.get $handle) (global.get $set))
      (i32.or (i32.shl (global.get $set) (i32.const 4)) (i32.const 2)))
    (func $finish (param $copy i32) (result i32)
      (local $err i32)
      (call $drop-f (global.get $future))
      (global.set $future (i32.const 0))
      (if (global.get $set) (then (call $drop-set (global.get $set)) (global.set $set (i32.const 0))))
      (local.set $err (i32.or (i32.ne (local.get $copy) (i32.const 0))
         (i32.or {{P3_FAILED}} (i32.ne (i32.load8_u (i32.const 16)) (i32.const 0)))))
      {{P3_FINISH}})
    {{P3_FILE_HELPERS}}
    (func $start-future (result i32) (local $copy i32)
      (call $drop-s (global.get $stream))
      (global.set $stream (i32.const 0))
      (global.set $phase (i32.const 2))
      (local.set $copy (call $read (global.get $future) (i32.const 16)))
      (if (result i32) (i32.eq (local.get $copy) (i32.const -1))
        (then (call $wait (global.get $future)))
        (else (call $finish (local.get $copy)))))
    (func $drive (param $copy i32) (param $event i32) (result i32)
      {{P3_DRIVE}})
    (func (export "run") (result i32)
      {{P3_RUN_BODY}})
    (func (export "callback") (param $event i32) (param $handle i32) (param $copy i32) (result i32)
      ;; Native cancellation: settle any active buffer transfer before dropping its
      ;; writable end, then await the host's completion future. If the future is
      ;; already pending, retain its lease until the completion event.
      (if (i32.eq (local.get $event) (i32.const 6))
        (then
          (global.set $cancelled (i32.const 1))
          (if (i32.eq (global.get $phase) (i32.const 1))
            (then
              (call $join (global.get $stream) (i32.const 0))
              (drop (call $cancel-s (global.get $stream)))
              (return (call $start-future))))
          (if (i32.eq (global.get $phase) (i32.const 2))
            (then
              (return (i32.or (i32.shl (global.get $set) (i32.const 4)) (i32.const 2)))))
          {{P3_FILE_CANCEL}}
          unreachable))
      {{P3_FILE_CALLBACK}}
      (if (i32.and (i32.eq (global.get $phase) (i32.const 1)) (i32.eq (local.get $event) (i32.const 3)))
        (then
          (if (i32.ne (local.get $handle) (global.get $stream)) (then unreachable))
          (call $join (local.get $handle) (i32.const 0))
          (return (call $drive (local.get $copy) (i32.const 1)))))
      (if (i32.and (i32.eq (global.get $phase) (i32.const 2)) (i32.eq (local.get $event) (i32.const 4)))
        (then
          (if (i32.ne (local.get $handle) (global.get $future)) (then unreachable))
          (call $join (local.get $handle) (i32.const 0))
          (return (call $finish (local.get $copy)))))
      unreachable))
  (core instance $program-instance (instantiate $program (with "" (instance
    (export "memory" (memory $mem))
    (export "open-stream" (func $stream-new))
    (export "start-write" (func $write-lower))
    {{P3_FILE_EXPORTS}}
    (export "stream-write" (func $stream-write))
    (export "stream-cancel" (func $stream-cancel))
    (export "task-cancel" (func $task-cancel))
    (export "stream-drop" (func $stream-drop))
    (export "future-read" (func $future-read))
    (export "future-drop" (func $future-drop))
    (export "waitable-new" (func $wset-new))
    (export "waitable-drop" (func $wset-drop))
    (export "join" (func $join))
    (export "task-return" (func $task-return))
    (export "backpressure-inc" (func $bp-inc))
    (export "backpressure-dec" (func $bp-dec))))))
  (alias core export $program-instance "callback" (core func $cb))
  (func $run async (result $run-result)
    (canon lift (core func $program-instance "run") async (callback $cb)))
  (instance $run-instance (export "run" (func $run)))
  (export "wasi:cli/run@0.3.0" (instance $run-instance)))
