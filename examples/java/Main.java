public final class Main {
    public static void main(String[] args) {
        double[] readings = {-2.5, 2.5, 21.7};
        long sum = 0;
        for (int i = 0; i < 100_000; i++) {
            for (double celsius : readings) {
                sum += Weather.wholeDegrees(celsius);
            }
        }
        System.out.println(sum);
    }
}
