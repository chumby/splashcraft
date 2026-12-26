use crate::matrix::Matrix;
use crate::matrix3d::Matrix3D;
use crate::perspective_projection::PerspectiveProjection;
use swf::ColorTransform;

/// Represents the transform for a DisplayObject.
/// This includes both the transformation matrix and the color transform.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Transform {
    pub matrix: Matrix,
    /// SplashCraft: for an object in space; `matrix` doesn't count then. Never set in what
    /// `TransformStack::transform` gives: see `TransformStack::projection`.
    pub matrix3d: Option<Matrix3D>,
    pub color_transform: ColorTransform,
    pub perspective_projection: Option<PerspectiveProjection>,
}

/// SplashCraft: the plane a perspective is for: its matrix, and the perspective in its own
/// coordinates.
#[derive(Clone, Copy, Default)]
struct View {
    matrix: Matrix,
    perspective: PerspectiveProjection,
}

/// SplashCraft: what is drawn in an object in space is flat; it is projected as a whole.
#[derive(Clone, Copy)]
struct Space {
    /// From the flat coordinates to the view's space.
    world: Matrix3D,
    /// From the flat coordinates to where they are seen.
    projection: Matrix3D,
}

#[derive(Clone, Default)]
struct Entry {
    transform: Transform,
    view: View,
    space: Option<Space>,
}

pub struct TransformStack {
    entries: Vec<Entry>,
    /// The stage's width in pixels, which the focal length of every perspective is for.
    stage_width: f32,
}

impl TransformStack {
    pub fn new() -> Self {
        Self {
            entries: vec![Entry::default()],
            stage_width: 500.0,
        }
    }

    pub fn set_stage_width(&mut self, width: f32) {
        self.stage_width = width;
    }

    /// SplashCraft: a stack for drawing into a picture what is drawn here now, moved by `offset`.
    pub fn offscreen(&self, offset: Matrix) -> Self {
        let top = self.top();
        let matrix = offset * top.transform.matrix;
        let view = match top.space {
            None => View {
                matrix: offset * top.view.matrix,
                ..top.view
            },
            Some(_) => View { matrix, ..top.view },
        };
        let transform = Transform {
            matrix,
            ..Default::default()
        };
        Self {
            entries: vec![
                Entry::default(),
                Entry {
                    transform,
                    view,
                    space: None,
                },
            ],
            stage_width: self.stage_width,
        }
    }

    fn top(&self) -> &Entry {
        &self.entries[self.entries.len() - 1]
    }

    pub fn push(&mut self, transform: &Transform) {
        let top = self.top();
        let color_transform = top.transform.color_transform * transform.color_transform;
        let flat = top.transform.matrix;
        let mut view = top.view;
        let own = transform
            .perspective_projection
            .filter(|_| top.space.is_none());

        let (matrix, space) = if let Some(matrix3d) = &transform.matrix3d {
            if let Some(perspective) = own {
                // Of an object in space: in the coordinates of what it is in.
                view = View {
                    matrix: flat,
                    perspective,
                };
            }
            let parent = match top.space {
                Some(space) => space.world.multiply(&Matrix3D::from_matrix(flat)),
                None => {
                    let to_view = view.matrix.inverse().unwrap_or_default();
                    Matrix3D::from_matrix(to_view * flat)
                }
            };
            // The flat coordinates are as fine as the view's, for text, filters and thin lines.
            let m = view.matrix;
            let scale = (m.a * m.d - m.b * m.c).abs().sqrt();
            let scale = if scale.is_finite() && scale > 0.0 {
                scale
            } else {
                1.0
            };
            let world =
                parent
                    .multiply(matrix3d)
                    .multiply(&Matrix3D::scale(1.0 / scale, 1.0 / scale, 1.0));
            let projection = Matrix3D::from_matrix(view.matrix)
                .multiply(&view.perspective.projection(self.stage_width))
                .multiply(&world);
            let space = Space { world, projection };
            (Matrix::scale(scale, scale), Some(space))
        } else {
            let matrix = flat * transform.matrix;
            if let Some(perspective) = own {
                view = View {
                    matrix,
                    perspective,
                };
            }
            (matrix, top.space)
        };
        self.entries.push(Entry {
            transform: Transform {
                matrix,
                matrix3d: None,
                color_transform,
                perspective_projection: None,
            },
            view,
            space,
        });
    }

    pub fn pop(&mut self) {
        assert!(self.entries.len() > 1, "Transform stack underflow");
        self.entries.pop();
    }

    /// Flat: where `projection` is something, that comes after its matrix.
    pub fn transform(&self) -> Transform {
        self.top().transform.clone()
    }

    /// SplashCraft: what an object in space, or one inside it, is projected by.
    pub fn projection(&self) -> Option<Matrix3D> {
        self.top().space.map(|space| space.projection)
    }

    /// SplashCraft: all of it, from the coordinates of the object pushed last, `z` included.
    pub fn whole(&self) -> Matrix3D {
        let matrix = Matrix3D::from_matrix(self.top().transform.matrix);
        match self.projection() {
            Some(projection) => projection.multiply(&matrix),
            None => matrix,
        }
    }
}

impl Default for TransformStack {
    fn default() -> Self {
        TransformStack::new()
    }
}
