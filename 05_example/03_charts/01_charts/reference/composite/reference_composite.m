% 综合案例的 MATLAB 对照脚本（对应 01_charts 的案例 2「综合案例」：2×3 六面板综合图；需求见 综合案例.md）
% 用法：在 MATLAB 中运行本脚本，得到与窗口里案例 2 同布局的参考图（composite.png / composite.svg）。
% 注：散点噪声在本工程里用固定种子的 SplitMix64 生成（每次相同）；这里用 rng(0) 的 rand，
%     噪声数值不逐一相同，但分布（[-0.5, 0.5)）与趋势（y = x/2 + 噪声）一致。

rng(0);                                          % 固定随机种子
f = figure('Position', [100 100 1500 900]);

% 第 1 行第 1 列：多条折线图（正弦、余弦、半幅正弦，带图例与「峰值」标注）
subplot(2, 3, 1);
x = linspace(0, 2*pi, 100);
plot(x, sin(x), x, cos(x), x, sin(x)/2);
title('正弦与余弦'); xlabel('x'); ylabel('y');
legend('sin', 'cos', 'sin/2');
text(1.6, 0.5, '峰值');
annotation('textarrow', [0.28 0.30], [0.80 0.87]);   % 位置按窗口大小微调

% 第 1 行第 2 列：散点图与拟合直线
subplot(2, 3, 2);
xs = linspace(0, 10, 50);
ys = xs/2 + rand(1, 50) - 0.5;
scatter(xs, ys); hold on;
plot(xs, xs/2); hold off;
title('散点与拟合直线'); xlabel('x'); ylabel('y');

% 第 1 行第 3 列：对数坐标图（纵轴对数坐标，刻度 10、100、1000）
subplot(2, 3, 3);
xl = 1:10;
semilogy(xl, 2.^xl);
title('对数坐标 y = 2^x'); xlabel('x'); ylabel('y');

% 第 2 行第 1 列：柱状图（两组各 5 根并排，带图例）
subplot(2, 3, 4);
v1 = [3 5 2 7 4]; v2 = [2 4 6 1 3];
bar([v1; v2]');
title('分组柱状'); xlabel('组');
legend('A', 'B');

% 第 2 行第 2 列：双纵轴图（左轴 x²，右轴 √x）
subplot(2, 3, 5);
x2 = 0:10;
yyaxis left;  plot(x2, x2.^2); ylabel('左轴 x^2');
yyaxis right; plot(x2, sqrt(x2)); ylabel('右轴 sqrt(x)');
title('双纵轴'); xlabel('x');

% 第 2 行第 3 列：三维曲线（螺旋线）
subplot(2, 3, 6);
t = linspace(0, 6*pi, 200);
plot3(cos(t), sin(t), t/(3*pi));
title('三维曲线'); xlabel('x'); ylabel('y'); zlabel('z');
grid on; view(3);

% 导出（整张窗口 → PNG + SVG 矢量图）
exportgraphics(f, 'composite.png');
exportgraphics(f, 'composite.svg', 'ContentType', 'vector');
