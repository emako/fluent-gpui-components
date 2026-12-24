// MIT License
//
// Copyright (c) Microsoft Corporation. All rights reserved.
//
// Permission is hereby granted, free of charge, to any person obtaining a copy
// of this software and associated documentation files (the "Software"), to deal
// in the Software without restriction, including without limitation the rights
// to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
// copies of the Software, and to permit persons to whom the Software is
// furnished to do so, subject to the following conditions:
//
// The above copyright notice and this permission notice shall be included in all
// copies or substantial portions of the Software.
//
// THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
// IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
// FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
// AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
// LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
// OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
// SOFTWARE

//! WinUI AnimatedVisuals outlines in local coordinates around their composition pivots.
//! See vendor/microsoft-ui-xaml/controls/dev/AnimatedIcon/AnimatedVisuals (e07a84fb).

use gpui::{PathBuilder, Pixels, Point};

#[expect(clippy::approx_constant, reason = "2.718 is a WinUI Bezier coordinate")]
pub(super) fn settings(p: &mut PathBuilder, map: impl Fn(f32, f32) -> Point<Pixels>) {
    p.move_to(map(-6.979, -2.258));
    p.cubic_bezier_to(
        map(-5.443, -4.914),
        map(-6.660, -3.243),
        map(-6.136, -4.147),
    );
    p.cubic_bezier_to(
        map(-4.978, -5.031),
        map(-5.326, -5.044),
        map(-5.142, -5.090),
    );
    p.line_to(map(-3.323, -4.440));
    p.cubic_bezier_to(
        map(-2.220, -4.962),
        map(-2.874, -4.280),
        map(-2.380, -4.513),
    );
    p.cubic_bezier_to(
        map(-2.184, -5.097),
        map(-2.204, -5.006),
        map(-2.192, -5.051),
    );
    p.line_to(map(-1.869, -6.828));
    p.cubic_bezier_to(
        map(-1.534, -7.173),
        map(-1.838, -7.000),
        map(-1.705, -7.137),
    );
    p.cubic_bezier_to(map(0.000, -7.333), map(-1.033, -7.280), map(-0.520, -7.333));
    p.cubic_bezier_to(map(1.533, -7.173), map(0.520, -7.333), map(1.033, -7.279));
    p.cubic_bezier_to(map(1.867, -6.828), map(1.704, -7.137), map(1.836, -7.000));
    p.line_to(map(2.183, -5.097));
    p.cubic_bezier_to(map(3.187, -4.403), map(2.269, -4.628), map(2.718, -4.318));
    p.cubic_bezier_to(map(3.322, -4.440), map(3.233, -4.411), map(3.278, -4.424));
    p.line_to(map(4.977, -5.031));
    p.cubic_bezier_to(map(5.443, -4.914), map(5.141, -5.090), map(5.326, -5.044));
    p.cubic_bezier_to(map(6.979, -2.258), map(6.136, -4.147), map(6.660, -3.243));
    p.cubic_bezier_to(map(6.847, -1.796), map(7.033, -2.092), map(6.980, -1.909));
    p.line_to(map(5.506, -0.658));
    p.cubic_bezier_to(map(5.407, 0.559), map(5.143, -0.350), map(5.099, 0.196));
    p.cubic_bezier_to(map(5.506, 0.658), map(5.437, 0.595), map(5.470, 0.628));
    p.line_to(map(6.847, 1.797));
    p.cubic_bezier_to(map(6.979, 2.258), map(6.980, 1.910), map(7.033, 2.092));
    p.cubic_bezier_to(map(5.443, 4.915), map(6.660, 3.243), map(6.136, 4.148));
    p.cubic_bezier_to(map(4.977, 5.032), map(5.326, 5.045), map(5.141, 5.091));
    p.line_to(map(3.322, 4.440));
    p.cubic_bezier_to(map(2.220, 4.962), map(2.873, 4.280), map(2.380, 4.513));
    p.cubic_bezier_to(map(2.183, 5.098), map(2.204, 5.006), map(2.191, 5.052));
    p.line_to(map(1.867, 6.829));
    p.cubic_bezier_to(map(1.533, 7.173), map(1.836, 7.001), map(1.704, 7.137));
    p.cubic_bezier_to(map(0.000, 7.334), map(1.033, 7.279), map(0.520, 7.334));
    p.cubic_bezier_to(map(-1.534, 7.173), map(-0.520, 7.334), map(-1.033, 7.280));
    p.cubic_bezier_to(map(-1.869, 6.828), map(-1.705, 7.137), map(-1.838, 7.000));
    p.line_to(map(-2.184, 5.098));
    p.cubic_bezier_to(map(-3.187, 4.404), map(-2.269, 4.629), map(-2.718, 4.318));
    p.cubic_bezier_to(map(-3.323, 4.440), map(-3.233, 4.412), map(-3.279, 4.424));
    p.line_to(map(-4.978, 5.032));
    p.cubic_bezier_to(map(-5.443, 4.915), map(-5.142, 5.091), map(-5.326, 5.045));
    p.cubic_bezier_to(map(-6.979, 2.258), map(-6.136, 4.148), map(-6.660, 3.243));
    p.cubic_bezier_to(map(-6.848, 1.797), map(-7.033, 2.092), map(-6.981, 1.910));
    p.line_to(map(-5.507, 0.658));
    p.cubic_bezier_to(map(-5.407, -0.558), map(-5.144, 0.350), map(-5.099, -0.195));
    p.cubic_bezier_to(
        map(-5.507, -0.658),
        map(-5.437, -0.594),
        map(-5.471, -0.628),
    );
    p.line_to(map(-6.848, -1.796));
    p.cubic_bezier_to(
        map(-6.979, -2.258),
        map(-6.981, -1.909),
        map(-7.033, -2.092),
    );
    p.close();
    p.move_to(map(-6.064, -2.263));
    p.line_to(map(-4.948, -1.315));
    p.cubic_bezier_to(
        map(-4.750, -1.117),
        map(-4.877, -1.254),
        map(-4.811, -1.188),
    );
    p.cubic_bezier_to(map(-4.948, 1.315), map(-4.133, -0.391), map(-4.222, 0.698));
    p.line_to(map(-6.064, 2.263));
    p.cubic_bezier_to(map(-4.990, 4.120), map(-5.812, 2.938), map(-5.449, 3.565));
    p.line_to(map(-3.613, 3.628));
    p.cubic_bezier_to(map(-3.342, 3.555), map(-3.525, 3.596), map(-3.434, 3.572));
    p.cubic_bezier_to(map(-1.335, 4.943), map(-2.404, 3.384), map(-1.506, 4.005));
    p.line_to(map(-1.073, 6.382));
    p.cubic_bezier_to(map(0.000, 6.471), map(-0.721, 6.441), map(-0.362, 6.471));
    p.cubic_bezier_to(map(1.072, 6.382), map(0.362, 6.471), map(0.720, 6.441));
    p.line_to(map(1.335, 4.943));
    p.cubic_bezier_to(map(1.407, 4.672), map(1.352, 4.851), map(1.375, 4.760));
    p.cubic_bezier_to(map(3.613, 3.628), map(1.728, 3.775), map(2.715, 3.307));
    p.line_to(map(4.990, 4.120));
    p.cubic_bezier_to(map(6.064, 2.263), map(5.448, 3.565), map(5.812, 2.938));
    p.line_to(map(4.948, 1.315));
    p.cubic_bezier_to(map(4.749, 1.117), map(4.877, 1.254), map(4.810, 1.188));
    p.cubic_bezier_to(map(4.948, -1.315), map(4.132, 0.391), map(4.222, -0.698));
    p.line_to(map(6.064, -2.263));
    p.cubic_bezier_to(map(4.990, -4.120), map(5.812, -2.938), map(5.448, -3.565));
    p.line_to(map(3.613, -3.627));
    p.cubic_bezier_to(map(3.342, -3.555), map(3.525, -3.595), map(3.434, -3.572));
    p.cubic_bezier_to(map(1.335, -4.942), map(2.405, -3.384), map(1.506, -4.005));
    p.line_to(map(1.072, -6.382));
    p.cubic_bezier_to(map(0.000, -6.471), map(0.720, -6.441), map(0.362, -6.471));
    p.cubic_bezier_to(
        map(-1.073, -6.382),
        map(-0.362, -6.471),
        map(-0.721, -6.441),
    );
    p.line_to(map(-1.335, -4.943));
    p.cubic_bezier_to(
        map(-1.408, -4.671),
        map(-1.352, -4.851),
        map(-1.376, -4.759),
    );
    p.cubic_bezier_to(
        map(-3.613, -3.627),
        map(-1.729, -3.774),
        map(-2.716, -3.306),
    );
    p.line_to(map(-4.990, -4.120));
    p.cubic_bezier_to(
        map(-6.064, -2.263),
        map(-5.449, -3.565),
        map(-5.812, -2.938),
    );
    p.close();
    p.move_to(map(-2.157, -0.000));
    p.cubic_bezier_to(map(0.000, -2.157), map(-2.157, -1.191), map(-1.191, -2.157));
    p.cubic_bezier_to(map(2.157, -0.000), map(1.191, -2.157), map(2.157, -1.191));
    p.cubic_bezier_to(map(0.000, 2.157), map(2.157, 1.191), map(1.191, 2.157));
    p.cubic_bezier_to(map(-2.157, -0.000), map(-1.191, 2.157), map(-2.157, 1.191));
    p.close();
    p.move_to(map(-1.294, -0.000));
    p.cubic_bezier_to(map(0.000, 1.294), map(-1.294, 0.715), map(-0.715, 1.294));
    p.cubic_bezier_to(map(1.294, -0.000), map(0.715, 1.294), map(1.294, 0.715));
    p.cubic_bezier_to(map(0.000, -1.294), map(1.294, -0.715), map(0.715, -1.294));
    p.cubic_bezier_to(
        map(-1.294, -0.000),
        map(-0.715, -1.294),
        map(-1.294, -0.715),
    );
    p.close();
}

pub(super) fn back_head(p: &mut PathBuilder, map: impl Fn(f32, f32) -> Point<Pixels>) {
    p.move_to(map(-0.837, 6.868));
    p.cubic_bezier_to(map(-0.131, 6.836), map(-0.633, 7.054), map(-0.317, 7.040));
    p.cubic_bezier_to(map(-0.163, 6.129), map(0.055, 6.632), map(0.041, 6.315));
    p.line_to(map(-6.331, 0.499));
    p.line_to(map(-5.328, 0.489));
    p.line_to(map(-5.328, -0.511));
    p.line_to(map(-6.328, -0.501));
    p.line_to(map(-0.163, -6.129));
    p.cubic_bezier_to(map(-0.131, -6.836), map(0.041, -6.315), map(0.055, -6.632));
    p.cubic_bezier_to(
        map(-0.837, -6.868),
        map(-0.317, -7.040),
        map(-0.633, -7.054),
    );
    p.line_to(map(-7.753, -0.554));
    p.cubic_bezier_to(
        map(-7.993, -0.085),
        map(-7.893, -0.426),
        map(-7.973, -0.258),
    );
    p.cubic_bezier_to(
        map(-8.000, -0.001),
        map(-7.998, -0.058),
        map(-8.000, -0.030),
    );
    p.cubic_bezier_to(map(-7.994, 0.078), map(-8.000, 0.026), map(-7.998, 0.052));
    p.cubic_bezier_to(map(-7.753, 0.554), map(-7.976, 0.254), map(-7.895, 0.424));
    p.line_to(map(-0.837, 6.868));
    p.close();
}

pub(super) fn back_shaft(p: &mut PathBuilder, map: impl Fn(f32, f32) -> Point<Pixels>) {
    p.move_to(map(-5.334, 0.495));
    p.line_to(map(7.500, 0.499));
    p.line_to(map(7.500, -0.501));
    p.line_to(map(-5.331, -0.505));
    p.line_to(map(-5.334, 0.495));
    p.close();
}

pub(super) fn back_cap(p: &mut PathBuilder, map: impl Fn(f32, f32) -> Point<Pixels>) {
    p.move_to(map(7.500, 0.499));
    p.cubic_bezier_to(map(8.000, -0.001), map(7.776, 0.499), map(8.000, 0.275));
    p.cubic_bezier_to(map(7.500, -0.501), map(8.000, -0.277), map(7.776, -0.501));
    p.line_to(map(7.500, 0.499));
    p.close();
}

pub(super) fn find_handle(p: &mut PathBuilder, map: impl Fn(f32, f32) -> Point<Pixels>) {
    p.move_to(map(-0.633, 0.030));
    p.line_to(map(-4.143, 3.538));
    p.cubic_bezier_to(map(-4.143, 4.144), map(-4.310, 3.705), map(-4.310, 3.977));
    p.cubic_bezier_to(map(-3.596, 4.193), map(-3.994, 4.293), map(-3.763, 4.309));
    p.line_to(map(-3.537, 4.144));
    p.line_to(map(-0.032, 0.639));
    p.cubic_bezier_to(map(-0.378, 0.322), map(-0.032, 0.639), map(-0.206, 0.500));
    p.cubic_bezier_to(map(-0.633, 0.030), map(-0.550, 0.144), map(-0.633, 0.030));
    p.close();
}
