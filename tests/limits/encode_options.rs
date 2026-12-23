use nbt::{Compound, DecodeOptions, EncodeOptions, Encoding, ErrorKind, Value};

fn nested(depth: usize) -> Value {
    let mut value = Value::Compound(Compound::new());
    for _ in 1..depth {
        let mut outer = Compound::new();
        outer.insert("c", value);
        value = Value::Compound(outer);
    }
    value
}

fn on_big_stack(f: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(f)
        .unwrap()
        .join()
        .unwrap();
}

fn is_depth_error(err: &nbt::Error, limit: usize) -> bool {
    matches!(err.kind(), ErrorKind::MaxDepthExceeded { max, .. } if *max == limit)
}

#[test]
fn encode_options_defaults() {
    let options = EncodeOptions::default();
    assert_eq!(options, EncodeOptions::new());
    assert_eq!(options.max_depth(), None);
    assert_eq!(
        EncodeOptions::DEFAULT_MAX_DEPTH,
        DecodeOptions::DEFAULT_MAX_DEPTH
    );
    assert_eq!(options.with_max_depth(7).max_depth(), Some(7));
}

#[test]
fn a_raised_encode_depth_re_encodes_a_deep_value() {
    on_big_stack(|| {
        let deep = nested(600);
        let decode = DecodeOptions::new().with_max_depth(1000);
        let encode = EncodeOptions::new().with_max_depth(1000);
        for encoding in [Encoding::BigEndian, Encoding::NetworkLittleEndian] {
            let err = nbt::to_vec(&deep, encoding).unwrap_err();
            assert!(is_depth_error(&err, 512), "{err}");

            let bytes = nbt::to_vec_with(&deep, encoding, &encode).unwrap();
            let back: Value = nbt::from_slice_with(&bytes, encoding, &decode).unwrap();
            assert_eq!(back, deep);

            let mut out = Vec::new();
            nbt::to_writer_with(&mut out, &deep, encoding, &encode).unwrap();
            assert_eq!(out, bytes);
        }
        #[cfg(feature = "facet")]
        {
            assert!(is_depth_error(
                &nbt::facet::to_value(&deep).unwrap_err(),
                512
            ));
            assert_eq!(nbt::facet::to_value_with(&deep, &encode).unwrap(), deep);
        }

        let tight = EncodeOptions::new().with_max_depth(3);
        let err = nbt::to_vec_with(&nested(4), Encoding::LittleEndian, &tight).unwrap_err();
        assert!(is_depth_error(&err, 3));
        assert!(nbt::to_vec_with(&nested(3), Encoding::LittleEndian, &tight).is_ok());
        #[cfg(feature = "facet")]
        assert!(is_depth_error(
            &nbt::facet::to_value_with(&nested(4), &tight).unwrap_err(),
            3
        ));
    });
}
