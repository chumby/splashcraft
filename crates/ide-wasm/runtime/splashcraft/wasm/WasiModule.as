package splashcraft.wasm
{
	/** What converted modules that use the system interface (WASI) extend. */
	public class WasiModule extends WasmModule
	{
		private static const NAME:String = "wasi_snapshot_preview1";
		private var system:Wasi;

		public function WasiModule() {}

		/** The system the module's code runs on: its arguments, files, input and output. */
		public final function get wasi():Wasi
		{
			if (!system) system = new Wasi(this);
			return system;
		}

		/** A function of the system interface that the constructor's argument has comes first. */
		public override function $import(module:String, name:String):*
		{
			var given:Object = $imports ? $imports[module] : null;
			if (module == NAME && !(given && given[name] !== undefined) && name in wasi) return wasi[name];
			return super.$import(module, name);
		}
	}
}
