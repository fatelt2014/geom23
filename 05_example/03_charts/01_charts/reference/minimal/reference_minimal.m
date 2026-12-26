% 最小案例的 MATLAB 对照脚本（对应 01_charts 的案例 1「最小案例」：一条正弦曲线 y = sin(x)，只导出一张图）
% 用法：在 MATLAB 中运行本脚本，得到参考图 minimal.svg，与窗口里案例 1 及 release/01_charts/minimal.svg 对照。

x = linspace(0, 2*pi, 100);          % 0 到 2π 等距 100 点（含端点）
y = sin(x);                          % y = sin(x)

f = figure('Position', [100 100 900 520]);
plot(x, y);                          % 一条折线（MATLAB 默认蓝 #0072BD）
title('最小案例：y = sin(x)');
xlabel('x');
ylabel('y');
legend off;                          % 只有一条曲线，不显示图例

exportgraphics(f, 'minimal.svg', 'ContentType', 'vector');
