//! [`IntoMatrix`]: what can be given as a matrix.

use glam::{Mat3, Mat4};

/// A linear map of the space: a glam matrix, or numbers written by rows.
///
/// Rows of two numbers are for the plane, and leave the depth as it is. Of a [`Mat4`],
/// the translation counts and the perspective does not.
///
/// ```
/// use fernim_core::item::IntoMatrix;
/// use fernim_core::prelude::*;
///
/// let mut v = Line(ORIGIN, UP).build();
/// v.apply_matrix([[1.0, 1.0], [0.0, 1.0]]); // the top goes to the right
/// assert!((v.points[3] - UR).length() < 1e-6);
///
/// let by_rows = [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]];
/// let turn = Mat3::from_rotation_z(PI / 2.0);
/// assert!(by_rows.into_matrix().abs_diff_eq(turn.into_matrix(), 1e-6));
/// ```
pub trait IntoMatrix {
    /// The same map as a matrix of 4 × 4.
    fn into_matrix(self) -> Mat4;
}

impl IntoMatrix for Mat4 {
    fn into_matrix(self) -> Mat4 {
        self
    }
}

impl IntoMatrix for Mat3 {
    fn into_matrix(self) -> Mat4 {
        Mat4::from_mat3(self)
    }
}

impl IntoMatrix for [[f32; 3]; 3] {
    fn into_matrix(self) -> Mat4 {
        Mat3::from_cols_array_2d(&self).transpose().into_matrix()
    }
}

impl IntoMatrix for [[f32; 2]; 2] {
    fn into_matrix(self) -> Mat4 {
        let [[a, b], [c, d]] = self;
        [[a, b, 0.0], [c, d, 0.0], [0.0, 0.0, 1.0]].into_matrix()
    }
}
