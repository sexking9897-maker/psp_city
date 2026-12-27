// Arka plan müziği: kullanıcının koyduğu MP3 dosyasını ayrı bir iş parçacığında çalar.
use core::ffi::c_void;
use core::ptr::{addr_of_mut, null_mut};
use psp::sys::{self, IoOpenFlags, IoWhence, Mp3Handle};

const PATH: &[u8] = b"ms0:/PSP/GAME/sehir/sarki.mp3\0";

#[repr(C, align(64))]
struct Buf<const N: usize>([u8; N]);
static mut MP3: Buf<{ 16 * 1024 }> = Buf([0; 16 * 1024]);
static mut PCM: Buf<{ 4608 * 4 }> = Buf([0; 4608 * 4]);

unsafe fn play() {
    let fd = sys::sceIoOpen(PATH.as_ptr(), IoOpenFlags::RD_ONLY, 0);
    if fd.0 < 0 { return; } // dosya yoksa oyun sessiz çalışır

    // Baştaki ID3 etiketini (kapak resmi vb.) atla
    let mut h = [0u8; 10];
    sys::sceIoRead(fd, h.as_mut_ptr() as *mut c_void, 10);
    let start = if &h[..3] == b"ID3" {
        10 + h[6..10].iter().fold(0u32, |n, &b| (n << 7) | b as u32)
    } else { 0 };
    let end = sys::sceIoLseek32(fd, 0, IoWhence::End) as u32;

    sys::sceUtilityLoadModule(sys::Module::AvCodec);
    sys::sceUtilityLoadModule(sys::Module::AvMp3);
    if sys::sceMp3InitResource() < 0 { return; }

    let mut args = sys::SceMp3InitArg {
        mp3_stream_start: start, unk1: 0, mp3_stream_end: end, unk2: 0,
        mp3_buf: addr_of_mut!(MP3) as *mut c_void, mp3_buf_size: 16 * 1024,
        pcm_buf: addr_of_mut!(PCM) as *mut c_void, pcm_buf_size: 4608 * 4,
    };
    let id = sys::sceMp3ReserveMp3Handle(&mut args);
    if id < 0 { return; }
    let mp3 = Mp3Handle(id);

    let feed = || {
        let mut dst: *mut u8 = null_mut();
        let (mut space, mut pos) = (0i32, 0i32);
        sys::sceMp3GetInfoToAddStreamData(mp3, &mut dst, &mut space, &mut pos);
        sys::sceIoLseek32(fd, pos, IoWhence::Set);
        let n = sys::sceIoRead(fd, dst as *mut c_void, space as u32);
        sys::sceMp3NotifyAddStreamData(mp3, n.max(0));
    };

    feed();
    if sys::sceMp3Init(mp3) < 0 { return; }
    sys::sceMp3SetLoopNum(mp3, -1); // sürekli tekrarla

    let ch = sys::sceAudioChReserve(sys::AUDIO_NEXT_CHANNEL, 1152, sys::AudioFormat::Stereo);
    if ch < 0 { return; }

    loop {
        if sys::sceMp3CheckStreamDataNeeded(mp3) > 0 { feed(); }
        let mut out: *mut i16 = null_mut();
        let bytes = sys::sceMp3Decode(mp3, &mut out);
        if bytes <= 0 { break; }
        sys::sceAudioSetChannelDataLen(ch, bytes / 4);
        sys::sceAudioOutputPannedBlocking(ch, 0x8000, 0x8000, out as *mut c_void);
    }
}

unsafe extern "C" fn thread(_len: usize, _arg: *mut c_void) -> i32 {
    play();
    0
}

pub unsafe fn start() {
    let t = sys::sceKernelCreateThread(b"muzik\0".as_ptr(), thread, 0x12, 0x4000,
        sys::ThreadAttributes::USER, null_mut());
    if t.0 >= 0 {
        sys::sceKernelStartThread(t, 0, null_mut());
    }
}
