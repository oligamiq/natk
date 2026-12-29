pub fn oracle() -> Vec<u8> {
    assert_eq!(unicode_ident::UNICODE_VERSION, (18, 0, 0));
    (0..=0x10ffff)
        .map(|n| {
            char::from_u32(n).map_or(0, |c| {
                u8::from(c == '_' || unicode_ident::is_xid_start(c))
                    | (u8::from(unicode_ident::is_xid_continue(c)) * 2)
                    | (u8::from(c.is_whitespace()) * 4)
            })
        })
        .collect()
}
