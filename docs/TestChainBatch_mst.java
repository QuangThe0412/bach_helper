package mdware.common.batch.util.control;

import java.util.ArrayList;
import java.util.Iterator;
import java.util.List;

public class TestChainBatch_mst {
	public static void main(String[] args) {
		String propertyDir = "defaultroot/WEB-INF/properties";
		String executeMode = "release";
		String databaseUse = "use";
		String batchJobID = null;
		String[] parameters = null;
		databaseUse = "pool";

		BatchController controller = new BatchController();

//		batchJobID = args[0];
		//フジ特別対応。いかなる場合でもpoolでデータベース処理する

		controller.init(propertyDir, executeMode, databaseUse);
//		controller.callBatchProcess(batchJobID, parameters);
		
		List<String> jobs = getListJob();
		for (Iterator iterator = jobs.iterator(); iterator.hasNext()) {
			String job = (String) iterator.next();
			System.out.println("Job: " + job);
			controller.callBatchProcess(job, parameters);
		}

	}

	private static List<String> getListJob() {

		List<String> list = new ArrayList<String>();
		list.add("MSTB910-010"); 
		return list;

	}
}
