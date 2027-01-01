# No code: only tells the linker where some data of other components goes. See linker.lf.
# Cargo does not see a change made here: change `sdkconfig.defaults` too, or remove the build folder, to build again.
idf_component_register(LDFRAGMENTS linker.lf)
