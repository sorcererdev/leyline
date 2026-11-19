def test_roundtrip():
    original = {"name": "probe", "size": 3, "tags": ["a", "b"]}
    packed = pack(original)
    assert isinstance(packed, bytes)
    restored = unpack(packed)
    assert restored == original
    assert restored is not original
