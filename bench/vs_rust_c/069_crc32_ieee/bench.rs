fn main() {
    let poly = 0xedb8_8320u32;
    let mut crc = 0xffff_ffffu32;
    for idx in 0..128u32 {
        let msg_byte = (idx * 73 + 41) & 0xff;
        crc ^= msg_byte;
        for _ in 0..8 {
            if (crc & 1) == 1 {
                crc = (crc >> 1) ^ poly;
            } else {
                crc >>= 1;
            }
        }
    }
    println!("{}", !crc);
}
