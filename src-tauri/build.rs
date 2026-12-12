fn main() {
    let icon_dir = std::path::Path::new("icons");
    let icon_path = icon_dir.join("icon.png");

    std::fs::create_dir_all(icon_dir).expect("icons directory should be creatable");

    if !icon_path.exists() {
        let icon = image::ImageBuffer::<image::Rgba<u8>, Vec<u8>>::from_fn(2, 2, |x, y| {
            if (x + y) % 2 == 0 {
                image::Rgba([14_u8, 165_u8, 233_u8, 255_u8])
            } else {
                image::Rgba([255_u8, 255_u8, 255_u8, 255_u8])
            }
        });

        icon
            .save_with_format(&icon_path, image::ImageFormat::Png)
            .expect("default tray icon should be writable");
    }

    tauri_build::build()
}
