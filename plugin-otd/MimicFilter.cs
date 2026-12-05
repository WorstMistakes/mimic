using System;
using System.Diagnostics;
using System.Globalization;
using System.Net.Sockets;
using System.Numerics;
using System.Text;
using System.Threading;
using OpenTabletDriver.Plugin;
using OpenTabletDriver.Plugin.Attributes;
using OpenTabletDriver.Plugin.Output;
using OpenTabletDriver.Plugin.Tablet;

namespace MimicOTD
{
    /// <summary>
    /// Filtro de OpenTabletDriver que no modifica nada: solo copia la posición real del lápiz
    /// (en milímetros), la presión y la proximidad, y las envía por UDP local a mimic.
    /// </summary>
    [PluginName("mimic (overlay OBS)")]
    public class MimicFilter : IPositionedPipelineElement<IDeviceReport>, IDisposable
    {
        private UdpClient _udp;
        private Timer _infoTimer;
        private readonly object _lock = new object();
        private long _lastSendTicks = long.MinValue / 2;
        // Reloj de alta resolución: Environment.TickCount64 avanza de a ~15,6 ms en Windows
        private static readonly Stopwatch Clock = Stopwatch.StartNew();

        // Antes de transformar: las posiciones llegan en unidades crudas de la tableta.
        public PipelinePosition Position => PipelinePosition.PreTransform;

        [TabletReference]
        public TabletReference Tablet { get; set; }

        [Property("Puerto UDP"), DefaultPropertyValue(7374),
         ToolTip("Puerto donde escucha mimic. Déjalo en 7374 salvo que lo hayas cambiado en la app.")]
        public int Port { get; set; } = 7374;

        [Property("Envíos por segundo"), DefaultPropertyValue(240),
         ToolTip("Máximo de mensajes por segundo hacia el overlay. 240 es suficiente; más no se nota.")]
        public int MaxRate { get; set; } = 240;

        public event Action<IDeviceReport> Emit;

        public void Consume(IDeviceReport report)
        {
            try { Send(report); } catch { /* nunca romper el driver por el overlay */ }
            Emit?.Invoke(report);
        }

        private void EnsureStarted()
        {
            if (_udp != null) return;
            lock (_lock)
            {
                if (_udp != null) return;
                _udp = new UdpClient();
                _udp.Connect("127.0.0.1", Port);
                _infoTimer = new Timer(_ => { try { SendInfo(); } catch { } }, null, 0, 1000);
            }
        }

        private static string F(double v) => v.ToString("0.###", CultureInfo.InvariantCulture);

        private static string Esc(string s) => (s ?? "").Replace("\\", "\\\\").Replace("\"", "\\\"");

        private void SendInfo()
        {
            var t = Tablet;
            if (t == null || _udp == null) return;
            var d = t.Properties.Specifications.Digitizer;
            var pen = t.Properties.Specifications.Pen;
            var json = "{\"t\":\"tablet\",\"name\":\"" + Esc(t.Properties.Name) + "\",\"w\":" + F(d.Width) + ",\"h\":" + F(d.Height) +
                       ",\"maxX\":" + F(d.MaxX) + ",\"maxY\":" + F(d.MaxY) + ",\"maxP\":" + (pen?.MaxPressure ?? 0) + "}";
            var bytes = Encoding.UTF8.GetBytes(json);
            _udp.Send(bytes, bytes.Length);
        }

        private void Send(IDeviceReport report)
        {
            var t = Tablet;
            if (t == null) return;
            EnsureStarted();

            string json;
            if (report is OutOfRangeReport)
            {
                json = "{\"t\":\"pen\",\"range\":false}";
            }
            else if (report is IAbsolutePositionReport abs)
            {
                // Limita la frecuencia para no saturar (los cambios de rango siempre pasan)
                long now = Clock.ElapsedTicks;
                long minTicks = MaxRate > 0 ? Stopwatch.Frequency / MaxRate : 0;
                if (now - Interlocked.Read(ref _lastSendTicks) < minTicks) return;
                Interlocked.Exchange(ref _lastSendTicks, now);

                var d = t.Properties.Specifications.Digitizer;
                Vector2 p = abs.Position;
                double x = d.MaxX > 0 ? p.X * d.Width / d.MaxX : p.X;
                double y = d.MaxY > 0 ? p.Y * d.Height / d.MaxY : p.Y;

                double pressure = 0;
                uint maxP = t.Properties.Specifications.Pen?.MaxPressure ?? 0;
                if (report is ITabletReport tr && maxP > 0)
                    pressure = Math.Clamp(tr.Pressure / (double)maxP, 0, 1);

                string prox = "";
                if (report is IProximityReport pr)
                    prox = ",\"near\":" + (pr.NearProximity ? "true" : "false") + ",\"hover\":" + pr.HoverDistance;

                json = "{\"t\":\"pen\",\"range\":true,\"x\":" + F(x) + ",\"y\":" + F(y) + ",\"p\":" + F(pressure) + prox + "}";
            }
            else
            {
                return;
            }
            var bytes = Encoding.UTF8.GetBytes(json);
            _udp.Send(bytes, bytes.Length);
        }

        public void Dispose()
        {
            _infoTimer?.Dispose();
            _udp?.Dispose();
            _infoTimer = null;
            _udp = null;
        }
    }
}
