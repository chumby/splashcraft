//! Plays a SWF in Test Movie's player, headless, to a frame and prints what it
//! traced and writes the picture as a PPM:
//! `play_frame <swf> <frame> <out.ppm> [<width> <height>]` (development aid: checks embedded video plays).
use ide_player::{Gpu, RufflePlayer, TestPlayer, wgpu};
use ruffle_render_wgpu::backend::{create_wgpu_instance, request_adapter_and_device};

/// Runs a future that completes once polled (wgpu's native requests).
fn block_on<F: std::future::Future>(f: F) -> F::Output {
    let mut f = std::pin::pin!(f);
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    loop {
        if let std::task::Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
        std::thread::yield_now();
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let [_, swf, frame, out, size @ ..] = &args[..] else {
        eprintln!("usage: play_frame <swf> <frame> <out.ppm> [<width> <height>]");
        std::process::exit(2);
    };
    let frame: u32 = frame.parse().expect("frame");
    let instance = create_wgpu_instance(
        wgpu::Backends::PRIMARY,
        wgpu::BackendOptions::default(),
        None,
    );
    let (adapter, device, queue) = block_on(request_adapter_and_device(
        wgpu::Backends::PRIMARY,
        &instance,
        None,
        wgpu::PowerPreference::HighPerformance,
    ))
    .expect("a GPU");
    let gpu = Gpu {
        instance,
        adapter,
        device,
        queue,
    };
    let bytes = std::fs::read(swf).expect("the SWF");
    let (w, h) = match size {
        [w, h] => (w.parse().expect("width"), h.parse().expect("height")),
        _ => (400, 300),
    };
    // Files the movie loads are read from beside it.
    let folder = std::path::Path::new(swf).parent();
    let mut p =
        RufflePlayer::new(&gpu, &bytes, "movie.swf", folder, None, (w, h), 1.0).expect("a movie");
    let fps = std::env::var("FPS")
        .ok()
        .and_then(|f| f.parse().ok())
        .unwrap_or(24.0);
    for _ in 0..=frame {
        p.tick(1.0 / fps);
        // Movies that go by the clock (`getTimer()`) need the time to pass.
        if std::env::var_os("REAL_TIME").is_some() {
            std::thread::sleep(std::time::Duration::from_secs_f64(1.0 / fps));
        }
    }
    print!("{}", p.take_output());
    p.render();
    // Read the texture back.
    let t = p.texture().clone();
    let (tw, th) = (t.width(), t.height());
    let row = (tw * 4).div_ceil(256) * 256;
    let buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(row * th),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    enc.copy_texture_to_buffer(
        t.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buf,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row),
                rows_per_image: None,
            },
        },
        t.size(),
    );
    gpu.queue.submit([enc.finish()]);
    buf.slice(..).map_async(wgpu::MapMode::Read, |_| {});
    let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
    let data = buf.slice(..).get_mapped_range().expect("mapped");
    let mut ppm = format!("P6\n{tw} {th}\n255\n").into_bytes();
    for y in 0..th {
        for x in 0..tw {
            let i = (y * row + x * 4) as usize;
            ppm.extend(&data[i..i + 3]);
        }
    }
    std::fs::write(out, ppm).expect("writing");
}
