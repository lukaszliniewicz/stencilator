//! Tile-mode stencils with a solid margin, which can carry the key for a frame and a mark.
//! Without a margin they are the plain grids of [`crate::stencil`].

use crate::Error;
use crate::chart::TileChart;
use crate::colour::Rgb;
use crate::geometry::{Shapes, rectangle};
use crate::layout::GridLayout;

use super::{Blank, Mark, Plate, PlateSettings, check_lines};

/// The stencil of every colour not in `skip`, in palette order, with a margin of
/// [`PlateSettings::margin_mm`] round the grid. The frame, its film grooves and the mark
/// come from `settings` too; the rest of them only suit free-form plates and are ignored.
///
/// # Errors
///
/// [`Error::Stencil`] when the grid has no lines, and otherwise as [`super::build_plates`].
pub fn tile_plates(chart: &TileChart, settings: &PlateSettings, skip: &[Rgb]) -> Result<Vec<Plate>, Error> {
    check_tile_plates(settings)?;
    let grid = &chart.layout;
    check_lines(grid)?;
    let blank = Blank::new((along(grid, grid.width_px()), along(grid, grid.height_px())), settings)?;
    let mut openings = vec![Shapes::new(); chart.palette.len()];
    let margin = i64::from(blank.margin);
    let (tile, line) = (u64::from(grid.tile_px), u64::from(grid.line_px));
    // Rows go down the picture and up the plate, whose lines keep the picture's rounding.
    let edges = |index: u32| {
        let start = u64::from(index) * grid.pitch_px() + line;
        [start, start + tile].map(|px| margin + i64::from(along(grid, px)))
    };
    let columns: Vec<_> = (0..grid.tiles_x).map(edges).collect();
    let rows: Vec<_> = (0..grid.tiles_y).rev().map(edges).collect();
    for (row, labels) in rows.iter().zip(chart.labels.chunks(grid.tiles_x as usize)) {
        for (column, &label) in columns.iter().zip(labels) {
            let [x0, x1, y0, y1] =
                [column[0], column[1], row[0], row[1]].map(|at| i32::try_from(at).unwrap_or(i32::MAX));
            openings[label as usize].push(vec![rectangle(x0, y0, x1, y1)]);
        }
    }
    let tile_mm2 = grid.tile_mm() * grid.tile_mm();
    let mut plates = Vec::new();
    for (paint, (openings, &colour)) in openings.into_iter().zip(&chart.palette).enumerate() {
        if skip.contains(&colour) {
            continue;
        }
        #[allow(clippy::cast_precision_loss, reason = "at most a quarter of a million tiles")]
        let paint_mm2 = openings.len() as f64 * tile_mm2;
        let mut plate = blank.plate(paint, chart.palette.len(), colour, openings);
        plate.stem = "stencil";
        plate.paint_mm2 = paint_mm2;
        if !settings.finish.is_bare() {
            let openings = plate.openings.clone();
            plate.finish(settings, blank.body, &blank.outline, &openings, &Shapes::new())?;
        }
        plates.push(plate);
    }
    Ok(plates)
}

/// Checks the settings of tile stencils with a margin, as [`tile_plates`] does.
pub(crate) fn check_tile_plates(settings: &PlateSettings) -> Result<(), Error> {
    if settings.finish.mark == Mark::Coat {
        return Err(Error::Settings(
            "Tile stencils can be painted in any order, so mark them with their number or RAL code.".to_owned(),
        ));
    }
    settings.check()
}

/// `px` device pixels in whole micrometres, never more than they measure, so that a grid
/// fitted to the bed still fits.
fn along(grid: &GridLayout, px: u64) -> i32 {
    i32::try_from(px * 25_400 / u64::from(grid.dpi)).unwrap_or(i32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::inspect;
    use crate::plate::{FinishSettings, plate_files, registration_frame};
    use crate::registration::Film;

    /// A chart of `tiles_x` by `tiles_y` tiles of 3 mm with 0.8 mm lines, coloured by `label`.
    fn chart(tiles_x: u32, tiles_y: u32, label: impl Fn(u32, u32) -> u32) -> TileChart {
        let layout = crate::layout::pixel_layout((tiles_x, tiles_y), 3.0, 0.8, 300).unwrap();
        let labels = (0..tiles_y).flat_map(|y| (0..tiles_x).map(move |x| (x, y))).map(|(x, y)| label(x, y)).collect();
        TileChart { layout, palette: vec![[20, 20, 20], [200, 60, 40], [255, 255, 255]], labels }
    }

    fn margin(finish: FinishSettings) -> PlateSettings {
        PlateSettings { margin_mm: 8.0, finish, ..PlateSettings::default() }
    }

    const NUMBERED: FinishSettings = FinishSettings { mark: Mark::Number, ..FinishSettings::BARE };

    #[test]
    fn a_margin_surrounds_the_same_grid_the_right_way_up() {
        // Only the top left tile is the first colour.
        let chart = chart(4, 3, |x, y| u32::from((x, y) != (0, 0)));
        let plates = tile_plates(&chart, &margin(FinishSettings::BARE), &[]).unwrap();
        assert_eq!(
            plates.iter().map(Plate::file_name).collect::<Vec<_>>()[..2],
            ["stencil-01-141414.stl", "stencil-02-c83c28.stl"]
        );
        let (w, h) = plates[0].size_um;
        let near = |um: i32, mm: f64| assert!((f64::from(um) / 1000.0 - mm).abs() < 0.002, "{um} is not {mm} mm");
        near(w, chart.layout.width_mm() + 16.0);
        near(h, chart.layout.height_mm() + 16.0);
        let [hole] = &plates[0].openings[..] else { panic!("one hole") };
        let (left, top) = (hole[0].iter().map(|p| p.x).min().unwrap(), hole[0].iter().map(|p| p.y).max().unwrap());
        near(left, 8.0 + chart.layout.line_mm());
        near(h - top, 8.0 + chart.layout.line_mm());
        assert_eq!(plates[1].openings.len(), 11);
    }

    #[test]
    fn every_stencil_is_one_closed_solid_that_fits_the_frame() {
        let chart = chart(20, 16, |x, y| (x * 7 + y * 3) % 3);
        let settings = PlateSettings {
            registration_clearance_mm: Some(0.2),
            registration_rim_mm: Some(15.0),
            registration_extra_height_mm: Some(1.4),
            registration_film: Some(Film::Clip),
            ..margin(NUMBERED)
        };
        let plates = tile_plates(&chart, &settings, &[[255, 255, 255]]).unwrap();
        assert_eq!(plates.len(), 2);
        for plate in &plates {
            assert!(plate.mark().is_some_and(|mark| mark.applied));
            let mesh = inspect(&plate.mesh(1.0).unwrap());
            assert!(mesh.is_closed() && mesh.pieces == 1 && mesh.degenerate_triangles == 0, "{mesh:?}");
            // Holes through a solid, as its Euler number counts them. The mark is only a recess.
            assert_eq!(mesh.euler, 2 - 2 * i64::try_from(plate.openings.len()).unwrap());
        }
        let names: Vec<String> = plate_files(&plates, 1.0).unwrap().into_iter().map(|(name, _)| name).collect();
        assert_eq!(
            names,
            ["stencil-01-141414.stl", "stencil-02-c83c28.stl", "registration-frame.stl", "film-clip.stl"]
        );
        assert!(registration_frame(&plates).unwrap().size_um.0 > plates[0].size_um.0);
    }

    #[test]
    fn a_large_grid_is_cut_up_and_still_closes() {
        // Over 1,000 holes in the plate of the first colour, whose faces are cut into bands.
        let chart = chart(50, 45, |x, y| (x + y) % 2);
        let plates = tile_plates(&chart, &margin(NUMBERED), &[]).unwrap();
        let mesh = inspect(&plates[0].mesh(1.0).unwrap());
        assert!(mesh.is_closed() && mesh.pieces == 1, "{mesh:?}");
        assert_eq!(mesh.euler, 2 - 2 * i64::try_from(plates[0].openings.len()).unwrap());
    }

    #[test]
    fn what_tile_stencils_cannot_have_is_refused() {
        let grid = chart(3, 3, |_, _| 0);
        let coat = FinishSettings { mark: Mark::Coat, ..FinishSettings::BARE };
        assert!(tile_plates(&grid, &margin(coat), &[]).unwrap_err().to_string().contains("any order"));
        assert_eq!(tile_plates(&grid, &margin(NUMBERED), &grid.palette).unwrap(), []);
        let bare = TileChart { layout: GridLayout { line_px: 0, ..grid.layout }, ..grid };
        assert!(tile_plates(&bare, &margin(NUMBERED), &[]).unwrap_err().to_string().contains("grid lines"));
    }
}
